//! C frontend: lowers C syntax trees (UAST from the tree-sitter C grammar) to
//! checked `uast::semantic` programs. Deterministic; no model is involved.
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
    BinaryOp, Expression, ExpressionKind as K, Function, Literal, Parameter, Program, Signedness,
    Statement, UnaryOp, ValueType,
};

mod c_type;
mod lowered;
mod lowering;
mod signature;
mod source_file;
mod target;
mod unit;

pub use c_type::CType;
pub use lowered::Lowered;
use lowering::Lowering;
use signature::Signature;
pub use source_file::SourceFile;
use target::Target;
use unit::Unit;

/// Byte order of the target, stated on every multi-byte load and store.
const ORDER: ByteOrder = ByteOrder::Little;

/// Name `main` is lowered to, so the Rust `main` can call it.
pub const ENTRY: &str = "c_main";

/// Line and column (1-based) of a byte offset.
fn position(source: &str, offset: u64) -> (usize, usize) {
    let offset = (offset as usize).min(source.len());
    let before = &source[..offset];
    let line = before.matches('\n').count() + 1;
    let column = before.rfind('\n').map_or(offset, |n| offset - n - 1) + 1;
    (line, column)
}

/// Lowers C files to one semantic program.
pub fn lower(files: &[SourceFile<'_>]) -> Result<Lowered> {
    let mut unit = Unit::default();
    // Spans of file k are moved by bases[k], so a diagnostic from the checker
    // maps back to one file.
    let mut bases = vec![];
    let mut base = 0u64;
    for file in files {
        bases.push(base);
        base += file.source.len() as u64 + 1;
    }
    for (index, file) in files.iter().enumerate() {
        let mut lowering = Lowering::new(file, bases[index], &mut unit);
        lowering.declarations()?;
    }
    unit.next_file = 0;
    for (index, file) in files.iter().enumerate() {
        let mut lowering = Lowering::new(file, bases[index], &mut unit);
        lowering.definitions()?;
    }
    for (name, (file, span)) in &unit.called {
        if !unit.defined.contains(name) {
            let (path, source, offset) = locate(files, &bases, *file, *span);
            let (line, column) = position(source, offset);
            return Err(Error::Located {
                path: path.to_string(),
                line,
                column,
                message: format!(
                    "calls `{name}`, which the input declares but does not define; \
                     add the file that defines it to the input"
                ),
            });
        }
    }
    let program = Program {
        functions: unit.functions,
        body: vec![],
        declarations: vec![],
    };
    if let Err(errors) = program.check() {
        let messages = errors
            .iter()
            .map(|error| {
                let file = bases
                    .iter()
                    .rposition(|b| *b <= error.span.start)
                    .unwrap_or(0);
                let (path, source, offset) = locate(files, &bases, file, error.span);
                let (line, column) = position(source, offset);
                format!("{path}:{line}:{column}: {}", error.message)
            })
            .collect::<Vec<_>>();
        bail!(
            "internal error: the C lowering produced an ill-typed program:\n{}",
            messages.join("\n")
        );
    }
    Ok(Lowered {
        program,
        exported: unit.exported,
        entry: unit.entry,
    })
}

fn locate<'a>(
    files: &'a [SourceFile<'_>],
    bases: &[u64],
    file: usize,
    span: Span,
) -> (&'a str, &'a str, u64) {
    (
        files[file].path,
        files[file].source,
        span.start.saturating_sub(bases[file]),
    )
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
    })
}

fn describe(t: &CType) -> String {
    match t {
        CType::Int { bits, signed } => format!("{}{bits}", if *signed { "int" } else { "uint" }),
        CType::Bool => "bool".into(),
        CType::Void => "void".into(),
        CType::Truth => "int".into(),
        CType::Pointer(e) => format!("pointer to {}", describe(e)),
    }
}

/// What a crate compiled from C promises, written beside it.
pub const NOTES: &str = "# C compilation\n\n\
Compiled deterministically from the C syntax tree (UAST) through `uast::semantic` \
to a Rust crate syntax tree, which was rendered and parsed back to check it. No model was used.\n\n\
Target data model: LP64, little-endian. `int` is 32 bits; `long`, `long long`, `size_t` and \
pointers are 64 bits; plain `char` is signed.\n\n\
- Integer arithmetic wraps (`wrapping_*`), as unsigned C arithmetic does. Signed overflow is \
undefined in C; wrapping is one of its allowed outcomes.\n\
- Division by zero, shifts by the operand width or more, and other undefined behavior panic \
instead of continuing.\n\
- A pointer is `*mut u8`; loads and stores read and write bytes in little-endian order \
without alignment requirements. Functions that take pointers or touch memory are `unsafe fn`.\n\
- A non-void function that reaches its end without returning panics (`unreachable!()`).\n\
- A program with `main` becomes a binary whose exit status is `main`'s result; otherwise \
the crate is a library and every non-`static` function is `pub`.\n";
