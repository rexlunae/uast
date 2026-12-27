//! C frontend: lowers C syntax trees (UAST from the tree-sitter C grammar) to
//! checked `uast_grammar::semantic` programs. Deterministic; no model is
//! involved.
//!
//! The target data model is LP64 and little-endian (x86-64 and AArch64 Linux
//! and macOS): `int` is 32 bits, `long`, `long long` and pointers are 64 bits,
//! and plain `char` is signed. Every construct outside the supported subset
//! is an error naming the file, line, column and construct; nothing is ever
//! approximated or skipped.
use crate::failure::{Context, Result};
use crate::{Error, bail};
use std::collections::{BTreeMap, HashMap, HashSet};
use uast_core::{AttributeValue, ByteOrder, NodeId, Span, Tree};
use uast_semantic::{
    BinaryOp, CallingConvention, Declaration, DeclarationKind, DeclarationMeta, Expression,
    ExpressionKind as K, Function, Global, Layout, Linkage, Literal, Parameter, Place, Program,
    Projection, Signedness, Statement, TypeDefinition, TypeId, UnaryOp, ValueType,
};

mod c_constant;
mod c_record;
mod c_type;
mod definition;
mod designator;
mod extern_use;
mod externs;
mod globals;
mod initializers;
mod lossless;
mod lowered;
mod lowering;
mod lvalue;
mod named_constant;
mod named_constants;
mod namespaces;
mod places;
mod quoted_include;
mod runtime_prototypes;
mod signature;
mod source_file;
mod source_set;
mod static_function;
mod static_linkage;
mod target;
mod type_binding;
mod type_bindings;
mod typedef;
mod types;
mod unit;
mod variable;

pub use c_constant::CConstant;
use c_record::CRecord;
pub use c_type::CType;
use definition::Definition;
use designator::Designator;
use extern_use::ExternUse;
use lossless::Lossless;
pub use lowered::Lowered;
use lowering::Lowering;
use lvalue::{Local, Lvalue};
use named_constant::NamedConstant;
use quoted_include::QuotedInclude;
use signature::Signature;
pub use source_file::SourceFile;
pub use source_set::SourceSet;
use static_function::StaticFunction;
use static_linkage::StaticLinkage;
use target::Target;
use type_binding::TypeBinding;
use type_bindings::TypeBindings;
use typedef::Typedef;
use unit::Unit;
use variable::{Storage, Variable};

/// Byte order of the target, stated on every multi-byte load and store.
const ORDER: ByteOrder = ByteOrder::Little;

/// A quoted include resolved to an input file: the target file, the C++
/// namespace the include sits in, and its declaration order.
type IncludeEdge = (usize, Vec<String>, usize);

/// Each file's resolved quoted includes.
type IncludeEdges = HashMap<usize, Vec<IncludeEdge>>;

/// Name `main` is lowered to, so the Rust `main` can call it.
pub const ENTRY: &str = "c_main";

/// What a value of the pointer type `ty` is declared to point at, when it
/// is a type whose values have a layout a reference can reach.
fn pointee(ty: &CType) -> Option<ValueType> {
    let CType::Pointer(target) = ty else {
        return None;
    };
    match &**target {
        CType::Int { .. } | CType::Pointer(_) | CType::Record(_) | CType::Array { .. } => {
            Some(target.value_type())
        }
        CType::Bool | CType::Void | CType::Truth | CType::Unsized(_) => None,
    }
}

/// Line and column (1-based) of a byte offset.
fn position(source: &str, offset: u64) -> (usize, usize) {
    let offset = (offset as usize).min(source.len());
    let before = &source[..offset];
    let line = before.matches('\n').count() + 1;
    let column = before.rfind('\n').map_or(offset, |n| offset - n - 1) + 1;
    (line, column)
}

/// Lowers C files to one semantic program.
///
/// Each pass visits the files in order through `files`, which may load each
/// one when it is visited and drop it after; no syntax tree is kept between
/// visits.
pub fn lower<S: SourceSet + ?Sized>(files: &mut S) -> Result<Lowered> {
    lower_with(files, false, false)
}

/// [`lower`], where with `externs_from_use` a function or value the input
/// uses but declares nowhere is the system's, from a header the input does
/// not have: a function is declared as its calls use it, and a value is
/// the system's constant of that name (`DeclarationKind`). Without it,
/// such a use is an error. With `separate_units`, a global the input
/// declares `extern` but does not define is declared for the merge to
/// reconcile with the unit that defines it, instead of an error.
pub fn lower_with<S: SourceSet + ?Sized>(
    files: &mut S,
    externs_from_use: bool,
    separate_units: bool,
) -> Result<Lowered> {
    let mut unit = Unit {
        externs_from_use,
        separate_units,
        ..Unit::default()
    };
    // Spans of file k are moved by bases[k], so a diagnostic from the checker
    // maps back to one file. They are known once the first pass has seen
    // every file.
    let mut bases = Vec::with_capacity(files.len());
    let mut positions = crate::crate_lowering::Positions::default();
    let mut base = 0u64;
    for index in 0..files.len() {
        files.visit(index, &mut |file| {
            bases.push(base);
            positions.add(file.path, base, file.source);
            base += file.source.len() as u64 + 1;
            Lowering::new(file, bases[index], &mut unit).declarations()
        })?;
    }
    // Whether a definition is exported can depend on a `static` prototype in
    // a header included from another input file, which every file has now
    // been declared for.
    unit.finish_declarations();
    // Function bodies are lowered again while they take the address of a
    // global not yet known to need one, so every access to such a global goes
    // through memory.
    loop {
        let known = unit.memory_globals.len();
        unit.externs_changed = false;
        unit.next_file = 0;
        unit.functions.clear();
        unit.entry = None;
        for (index, base) in bases.iter().enumerate() {
            files.visit(index, &mut |file| {
                Lowering::new(file, *base, &mut unit).definitions()
            })?;
        }
        if unit.memory_globals.len() == known && !unit.externs_changed {
            break;
        }
    }
    // Spans recorded from a file's own tree, so not moved by its base.
    let undefined = if unit.separate_units {
        None
    } else {
        unit.used_globals
            .iter()
            .find(|(name, _)| !unit.global_index.contains_key(*name))
            .map(|(name, (file, span))| {
                (
                    *file,
                    span.start,
                    format!(
                        "uses the global `{name}`, which the input declares but does not define; \
                         add the file that defines it to the input"
                    ),
                )
            })
    };
    if let Some(diagnostic) = undefined {
        let mut located = locate(files, vec![diagnostic])?;
        let (path, line, column, message) = located.remove(0);
        return Err(Error::Located {
            path,
            line,
            column,
            message,
        });
    }
    let mut declarations = vec![];
    for (name, used) in &unit.externs {
        let span = Span {
            start: bases[used.at.0] + used.at.1.start,
            end: bases[used.at.0] + used.at.1.end,
        };
        declarations.push(Declaration {
            name: name.clone(),
            parameters: used
                .parameters
                .iter()
                .enumerate()
                .map(|(i, t)| Parameter::new(format!("a{i}"), t.value_type(), span))
                .collect(),
            return_type: used.ret.as_ref().map_or(ValueType::Unit, CType::value_type),
            span,
            kind: if used.variadic {
                DeclarationKind::VariadicFunction
            } else {
                DeclarationKind::Function
            },
        });
    }
    for (name, (ty, at)) in &unit.extern_constants {
        let span = Span {
            start: bases[at.0] + at.1.start,
            end: bases[at.0] + at.1.end,
        };
        declarations.push(Declaration {
            name: name.clone(),
            parameters: vec![],
            return_type: ty.value_type(),
            span,
            kind: DeclarationKind::Constant,
        });
    }
    // A function the input declares and calls but does not define in this
    // file is another file's: declare it as the program's, so merging the
    // units reconciles it with its definition (or leaves it as the system's).
    for (name, call_at) in &unit.called {
        if unit.defined.contains(name) || unit.externs.contains_key(name) {
            continue;
        }
        let Some(signature) = unit.signatures.get(name) else {
            continue;
        };
        let (file, span) = unit.declared_at.get(name).copied().unwrap_or(*call_at);
        let span = Span {
            start: bases[file] + span.start,
            end: bases[file] + span.end,
        };
        declarations.push(Declaration {
            name: name.clone(),
            parameters: signature
                .parameters
                .iter()
                .enumerate()
                .map(|(i, t)| Parameter::new(format!("a{i}"), t.value_type(), span))
                .collect(),
            return_type: signature.ret.value_type(),
            span,
            kind: DeclarationKind::Function,
        });
    }
    // A global this file declares `extern` and uses but does not define is
    // another unit's: declare it as the program's, so merging the units
    // reconciles it with its definition.
    if unit.separate_units {
        for (name, (file, span)) in &unit.used_globals {
            if unit.global_index.contains_key(name) {
                continue;
            }
            let Some(ty) = unit.global_types.get(name) else {
                continue;
            };
            let span = Span {
                start: bases[*file] + span.start,
                end: bases[*file] + span.end,
            };
            declarations.push(Declaration {
                name: name.clone(),
                parameters: vec![],
                return_type: ty.value_type(),
                span,
                kind: DeclarationKind::MutableGlobal,
            });
        }
    }
    let mut program = Program {
        claims: uast_semantic::Claims::default(),
        members: vec![],
        implementations: vec![],
        functions: unit.functions,
        body: vec![],
        declarations,
        types: unit.types,
        // Named constants first: a global's value may read one that a
        // later definition of it (after a tentative one) came to need, and
        // globals take their values in order. A constant's own value reads
        // no global.
        globals: {
            let (mut constants, rest): (Vec<_>, Vec<_>) =
                unit.globals.into_iter().partition(|g| g.constant);
            constants.extend(rest);
            constants
        },
        ..Program::default()
    };
    // C functions and globals that are not `static` have external linkage;
    // the pipeline merge needs that to keep them under one name across
    // units and to match declarations with definitions.
    for name in program
        .declarations
        .iter()
        .map(|d| d.name.clone())
        .collect::<Vec<_>>()
    {
        program.declaration_meta.insert(
            name,
            DeclarationMeta {
                linkage: Linkage::External,
                calling_convention: CallingConvention::C,
                ..DeclarationMeta::default()
            },
        );
    }
    for name in program
        .functions
        .iter()
        .map(|f| f.name.clone())
        .collect::<Vec<_>>()
    {
        if unit.exported.contains(&name) {
            let meta = program.function_meta.entry(name).or_default();
            meta.linkage = Linkage::External;
            meta.calling_convention = CallingConvention::C;
        }
    }
    for name in program
        .globals
        .iter()
        .map(|g| g.name.clone())
        .collect::<Vec<_>>()
    {
        if unit.external_globals.contains(&name) {
            program.global_meta.entry(name).or_default().linkage = Linkage::External;
        }
    }
    if let Err(errors) = program.check() {
        let diagnostics = errors
            .iter()
            .map(|error| {
                let file = bases
                    .iter()
                    .rposition(|b| *b <= error.span.start)
                    .unwrap_or(0);
                (
                    file,
                    error.span.start.saturating_sub(bases[file]),
                    error.message.clone(),
                )
            })
            .collect();
        let messages: Vec<String> = locate(files, diagnostics)?
            .into_iter()
            .map(|(path, line, column, message)| format!("{path}:{line}:{column}: {message}"))
            .collect();
        bail!(
            "internal error: the C lowering produced an ill-typed program:\n{}",
            messages.join("\n")
        );
    }
    let mut claims = uast_semantic::Claims::default();
    for function in &program.functions {
        let c_name = match &unit.entry {
            Some(entry) if *entry == function.name => "main",
            _ => function.name.as_str(),
        };
        if let Some(signature) = unit.signatures.get(c_name) {
            let targets = signature.parameters.iter().map(pointee).collect();
            claims.targets.insert(function.name.clone(), targets);
        }
        if let Some(locals) = unit.local_targets.get(c_name) {
            claims.locals.insert(function.name.clone(), locals.clone());
        }
    }
    for (record, of) in &unit.records {
        let targets: std::collections::BTreeMap<String, ValueType> = of
            .members
            .iter()
            .flatten()
            .filter_map(|(member, ty)| Some((member.clone(), pointee(ty)?)))
            .collect();
        if !targets.is_empty() {
            claims.fields.insert(*record, targets);
        }
    }
    // The C library's functions that give and take back memory, where the
    // input calls them and does not define them.
    use uast_semantic::MemoryRole;
    for (name, role) in [
        ("malloc", MemoryRole::Allocates { size: 0 }),
        ("calloc", MemoryRole::AllocatesZeroed { count: 0, size: 1 }),
        ("free", MemoryRole::Releases { pointer: 0 }),
        (
            "realloc",
            MemoryRole::Resizes {
                pointer: 0,
                size: 1,
            },
        ),
        ("strlen", MemoryRole::Measures { pointer: 0 }),
    ] {
        if program.declarations.iter().any(|d| d.name == name) {
            claims.roles.insert(name.to_string(), role);
        }
    }
    // A string literal's array is not written: C leaves a write to one
    // undefined.
    claims.constants = unit
        .strings
        .values()
        .filter(|name| program.globals.iter().any(|g| g.name == **name))
        .cloned()
        .collect();
    // A program with `main` is a binary: nothing outside it calls into it.
    if unit.entry.is_none() {
        claims.exported = unit.exported.iter().cloned().collect();
    }
    // What the C declarations say of the program's pointers, for
    // `Program::infer_references` to check.
    program.claims = claims;
    Ok(Lowered {
        program,
        exported: unit.exported,
        entry: unit.entry,
        positions,
    })
}

/// The path, line and column of each `(file, byte offset, message)`, in the
/// order given. The files are read in one more ordered pass over the set,
/// as the [`SourceSet`] contract promises, however the diagnostics are
/// ordered.
fn locate<S: SourceSet + ?Sized>(
    files: &mut S,
    diagnostics: Vec<(usize, u64, String)>,
) -> Result<Vec<(String, usize, usize, String)>> {
    let mut found: Vec<Option<(String, usize, usize)>> = vec![None; diagnostics.len()];
    for index in 0..files.len() {
        files.visit(index, &mut |source| {
            for (at, (file, offset, _)) in diagnostics.iter().enumerate() {
                if *file == index {
                    let (line, column) = position(source.source, *offset);
                    found[at] = Some((source.path.to_string(), line, column));
                }
            }
            Ok(())
        })?;
    }
    diagnostics
        .into_iter()
        .zip(found)
        .map(|((file, _, message), found)| {
            let (path, line, column) = found.ok_or_else(|| {
                Error::Input(format!("the source set did not provide file {file}"))
            })?;
            Ok((path, line, column, message))
        })
        .collect()
}

/// Binary operators of C, by spelling.
fn c_binary(op: &str) -> Option<BinaryOp> {
    Some(match op {
        "+" => BinaryOp::Add,
        "-" => BinaryOp::Subtract,
        "*" => BinaryOp::Multiply,
        "/" => BinaryOp::Divide,
        "%" => BinaryOp::Remainder,
        "&" => BinaryOp::BitAnd,
        "|" => BinaryOp::BitOr,
        "^" => BinaryOp::BitXor,
        "<<" => BinaryOp::ShiftLeft,
        ">>" => BinaryOp::ShiftRight,
        "==" => BinaryOp::Equal,
        "!=" => BinaryOp::NotEqual,
        "<" => BinaryOp::Less,
        "<=" => BinaryOp::LessEqual,
        ">" => BinaryOp::Greater,
        ">=" => BinaryOp::GreaterEqual,
        "&&" => BinaryOp::And,
        "||" => BinaryOp::Or,
        _ => return None,
    })
}

/// C integer promotion.
fn promote(t: &CType) -> CType {
    match t {
        CType::Int { bits, .. } if *bits < 32 => CType::INT,
        CType::Bool | CType::Truth => CType::INT,
        other => other.clone(),
    }
}

/// The usual arithmetic conversions, on two integer types.
fn common(a: &CType, b: &CType) -> CType {
    let (a, b) = (promote(a), promote(b));
    let (
        CType::Int {
            bits: ab,
            signed: asg,
        },
        CType::Int {
            bits: bb,
            signed: bsg,
        },
    ) = (&a, &b)
    else {
        return a;
    };
    if a == b {
        return a;
    }
    if asg == bsg {
        return if ab >= bb { a } else { b };
    }
    let (unsigned, signed) = if *asg { (&b, &a) } else { (&a, &b) };
    let (CType::Int { bits: ub, .. }, CType::Int { bits: sb, .. }) = (unsigned, signed) else {
        unreachable!()
    };
    if ub >= sb {
        unsigned.clone()
    } else {
        signed.clone()
    }
}

/// Reduces `value` to a `bits`-wide integer of the given signedness.
fn wrap(value: i128, bits: u16, signed: bool) -> i128 {
    let bits = u32::from(bits);
    if bits >= 128 {
        return value;
    }
    let mask = (1i128 << bits) - 1;
    let low = value & mask;
    if signed && low >> (bits - 1) == 1 {
        low - (1i128 << bits)
    } else {
        low
    }
}

fn fixed_literal(value: i128, bits: u16, signed: bool, span: Span) -> Expression {
    Expression::new(
        K::Literal(Literal::Fixed {
            value: value.to_string(),
            bits,
            signedness: if signed {
                Signedness::Signed
            } else {
                Signedness::Unsigned
            },
        }),
        span,
    )
}

/// The integer a constant integer expression evaluates to: literals, and
/// conversions and C operators applied to them.
fn fold(e: &Expression) -> Option<i128> {
    match &e.kind {
        K::Literal(_) => literal_value(e),
        K::Convert { to, value } => {
            let v = fold(value)?;
            match to {
                ValueType::Fixed { bits, signedness } => {
                    Some(wrap(v, *bits, *signedness == Signedness::Signed))
                }
                ValueType::Boolean => Some(i128::from(v != 0)),
                _ => None,
            }
        }
        K::Unary { op, operand } => {
            let v = fold(operand)?;
            match op {
                UnaryOp::Negate => Some(-v),
                UnaryOp::BitNot => Some(!v),
                UnaryOp::Not => Some(i128::from(v == 0)),
            }
        }
        K::Binary { op, left, right } => {
            let (a, b) = (fold(left)?, fold(right)?);
            let value = match op {
                BinaryOp::Add => a.checked_add(b)?,
                BinaryOp::Subtract => a.checked_sub(b)?,
                BinaryOp::Multiply => a.checked_mul(b)?,
                BinaryOp::Divide => a.checked_div(b)?,
                BinaryOp::Remainder => a.checked_rem(b)?,
                BinaryOp::BitAnd => a & b,
                BinaryOp::BitOr => a | b,
                BinaryOp::BitXor => a ^ b,
                BinaryOp::ShiftLeft => a.checked_shl(u32::try_from(b).ok()?)?,
                BinaryOp::ShiftRight => a.checked_shr(u32::try_from(b).ok()?)?,
                BinaryOp::Equal => i128::from(a == b),
                BinaryOp::NotEqual => i128::from(a != b),
                BinaryOp::Less => i128::from(a < b),
                BinaryOp::LessEqual => i128::from(a <= b),
                BinaryOp::Greater => i128::from(a > b),
                BinaryOp::GreaterEqual => i128::from(a >= b),
                BinaryOp::And => i128::from(a != 0 && b != 0),
                BinaryOp::Or => i128::from(a != 0 || b != 0),
                _ => return None,
            };
            // The operands share the result's integer type; wrap to it.
            match fold_type(left) {
                Some((bits, signed))
                    if !matches!(
                        op,
                        BinaryOp::Equal
                            | BinaryOp::NotEqual
                            | BinaryOp::Less
                            | BinaryOp::LessEqual
                            | BinaryOp::Greater
                            | BinaryOp::GreaterEqual
                            | BinaryOp::And
                            | BinaryOp::Or
                    ) =>
                {
                    Some(wrap(value, bits, signed))
                }
                _ => Some(value),
            }
        }
        _ => None,
    }
}

/// The integer type of a constant expression, when it is a fixed integer.
fn fold_type(e: &Expression) -> Option<(u16, bool)> {
    match &e.kind {
        K::Literal(Literal::Fixed {
            bits, signedness, ..
        }) => Some((*bits, *signedness == Signedness::Signed)),
        K::Convert {
            to: ValueType::Fixed { bits, signedness },
            ..
        } => Some((*bits, *signedness == Signedness::Signed)),
        K::Unary { operand, .. } => fold_type(operand),
        K::Binary { left, .. } => fold_type(left),
        _ => None,
    }
}

/// The integer a literal expression holds, if it is one.
fn literal_value(e: &Expression) -> Option<i128> {
    match &e.kind {
        K::Literal(Literal::Fixed { value, .. }) => value.parse().ok(),
        K::Literal(Literal::Boolean(b)) => Some(i128::from(*b)),
        _ => None,
    }
}

fn binary(op: BinaryOp, left: Expression, right: Expression, span: Span) -> Expression {
    Expression::new(
        K::Binary {
            op,
            left: Box::new(left),
            right: Box::new(right),
        },
        span,
    )
}

fn null(span: Span) -> Expression {
    Expression::new(
        K::Convert {
            to: ValueType::Pointer,
            value: Box::new(fixed_literal(0, 64, false, span)),
        },
        span,
    )
}

/// A value to start a variable C leaves uninitialized: reading it before a
/// write is undefined in C, so any value is a faithful translation.
fn zero(t: &CType, span: Span) -> Result<Expression> {
    Ok(match t {
        CType::Int { bits, signed } => fixed_literal(0, *bits, *signed, span),
        CType::Bool | CType::Truth => Expression::new(K::Literal(Literal::Boolean(false)), span),
        CType::Pointer(_) => null(span),
        CType::Void => bail!("a variable cannot have type void"),
        CType::Record(_) | CType::Array { .. } => Expression::new(K::Zero(t.value_type()), span),
        CType::Unsized(_) => bail!("an array without a length"),
    })
}

fn describe(t: &CType) -> String {
    match t {
        CType::Int { bits, signed } => format!("{}{bits}", if *signed { "int" } else { "uint" }),
        CType::Bool => "bool".into(),
        CType::Void => "void".into(),
        CType::Truth => "int".into(),
        CType::Pointer(e) => format!("pointer to {}", describe(e)),
        CType::Record(_) => "a struct or union".into(),
        CType::Array {
            element, length, ..
        } => format!("array of {length} {}", describe(element)),
        CType::Unsized(e) => format!("array of {}", describe(e)),
    }
}

/// What a crate compiled from C promises, written beside it.
pub const NOTES: &str = "# C compilation\n\n\
Compiled deterministically from the C syntax tree (UAST) through `uast_grammar::semantic` \
to a Rust crate syntax tree, which was rendered and parsed back to check it. No model was used.\n\n\
Target data model: LP64, little-endian. `int` is 32 bits; `long`, `long long`, `size_t` and \
pointers are 64 bits; plain `char` is signed.\n\n\
- Integer arithmetic wraps (`wrapping_*`), as unsigned C arithmetic does. Signed overflow is \
undefined in C; wrapping is one of its allowed outcomes.\n\
- Division by zero, shifts by the operand width or more, and other undefined behavior panic \
instead of continuing.\n\
- A pointer parameter that the whole program uses only to read or write one value (a \
variable of its caller, or a part of one) is a reference: `&T`, or `&mut T` when it is written \
through, or an `Option` of one when it may be null. A null pointer where C required a value \
stops the program. The variable such references reach is read and written in place.\n\
- A pointer variable that holds what `malloc` or `calloc` returned for exactly one value, and \
is used only to read, write and lend that value and to `free` it, is a `Box<T>`: `free` is \
`drop`, memory never freed is released where the variable's scope ends, and a test of it for \
null is taken as false and its branch removed, since a Rust allocation that fails ends the \
program instead of returning null.\n\
- Any other pointer is `*mut u8`; loads and stores through it read and write bytes in \
little-endian order without alignment requirements. Functions that take such pointers or touch \
memory through them are `unsafe fn`.\n\
- A struct or union is a `#[repr(C)]` struct or union with the same layout; an array is \
`[T; N]`; a global or `static` local is a `static mut`; a string literal is a `static mut` byte \
array. A variable whose address is taken is reached only through that address.\n\
- A non-void function that reaches its end without returning panics (`unreachable!()`).\n\
- A program with `main` becomes a binary whose exit status is `main`'s result; otherwise \
the crate is a library and every non-`static` function is `pub`.\n";
