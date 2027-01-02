//! Lowers a checked `uast_grammar::semantic` program to a Rust crate UAST.
//!
//! Each semantic construct maps to Rust with the same meaning: `Fixed`
//! arithmetic wraps (`wrapping_*`), division and remainder truncate, and
//! loads and stores move bytes in the stated order through raw pointers.
//! A pointer is `*mut u8` (an address of a byte); a reference to an access
//! is `&T`, `&mut T` or an `Option` of one. Functions that touch memory
//! through pointers, or take one, are `unsafe fn`. A construct with no exact
//! Rust form here is an error; nothing is approximated.
use crate::bail;
use crate::failure::{Context, Result};
use crate::rust_crate::{Crate, FileContent, Syntax as S};
use std::collections::{HashMap, HashSet};
use uast_core::ByteOrder;
use uast_semantic::{
    BinaryOp, DeclarationKind, Expression, ExpressionKind as K, Function, Literal, Program,
    Signedness, Statement, UnaryOp, ValueType,
};

mod addressed;
mod aggregates;
mod exception_report;
mod external_crates;
mod generators;
mod interfaces;
mod lowerer;
mod members;
mod modules;
mod position_file;
mod positions;
mod references;
mod shape;
mod vectors;

pub use exception_report::ExceptionReport;
pub use external_crates::ExternalCrates;
use lowerer::{Lowerer, exception_variant_name, foreign_exception_variant, if_expr};
pub use positions::Positions;
pub use shape::Shape;

const KEYWORDS: &[&str] = &[
    "as", "break", "const", "continue", "else", "enum", "extern", "false", "fn", "for", "if",
    "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return", "static",
    "struct", "trait", "true", "type", "unsafe", "use", "where", "while", "async", "await", "dyn",
    "abstract", "become", "box", "do", "final", "macro", "override", "priv", "typeof", "unsized",
    "virtual", "yield", "try", "gen",
];

/// The names Rust keeps for itself, which no raw identifier may spell
/// (`self`, `Self`, `super`, `crate`, `_`), and the values of the prelude
/// the lowering writes or a pattern may (`Some`, `None`, `Ok`, `Err`),
/// which a function, variable or field of that name would hide or a
/// binding of it would match. Each is spelled with `_` after it, as many
/// as make it no other name of the program ([`aggregates::Names`]).
const KEPT: [&str; 9] = [
    "self", "Self", "super", "crate", "_", "Some", "None", "Ok", "Err",
];

/// A Rust identifier for a source name: raw for a keyword, and for a name
/// Rust keeps ([`KEPT`]) as `kept` spells it.
pub(crate) fn spelled(name: &str, kept: &HashMap<String, String>) -> Result<String> {
    let valid = name
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !valid {
        bail!("`{name}` is not an identifier Rust can spell");
    }
    Ok(match kept.get(name) {
        Some(rust) => rust.clone(),
        None if KEYWORDS.contains(&name) => format!("r#{name}"),
        None => name.to_string(),
    })
}

/// The names of the methods a value has in Rust whatever its type is,
/// from the traits that are in scope everywhere: `Into` and `TryInto`,
/// which every type implements; `Clone` and `ToOwned`, which the records
/// this lowering writes do, and a `Box` of one; `AsRef` and `AsMut`,
/// which a `Box` does; `Drop`, which a record with a finalizer does; and
/// `SimdInto`, which every type implements and the `fearless_simd`
/// prelude brings in where the crate carries out its vector operations by
/// it. `value.name(..)` with one of these names may be Rust's method and
/// not the program's (it is, where Rust's takes the value as it stands or
/// borrows less of it), so a function of the program with such a name is
/// called by its path.
pub(crate) const EVERY_VALUE_HAS: [&str; 10] = [
    "into",
    "try_into",
    "clone",
    "clone_from",
    "to_owned",
    "clone_into",
    "as_ref",
    "as_mut",
    "drop",
    "simd_into",
];

pub(crate) fn tok(text: &str) -> S {
    S::token(text)
}

fn rust_type(t: ValueType) -> Result<S> {
    Ok(match t {
        ValueType::Fixed { bits, signedness } => {
            S::leaf("primitive_type", primitive(bits, signedness)?)
        }
        ValueType::Vector { .. } => vectors::vector_type(t)?,
        ValueType::Boolean => S::leaf("primitive_type", "bool"),
        ValueType::Pointer => S::node(
            "pointer_type",
            vec![
                tok("*"),
                S::leaf("mutable_specifier", "mut"),
                S::leaf("primitive_type", "u8").at("type"),
            ],
        ),
        ValueType::Unit => S::node("unit_type", vec![tok("("), tok(")")]),
        ValueType::Float => S::leaf("primitive_type", "f64"),
        ValueType::Float32 => S::leaf("primitive_type", "f32"),
        ValueType::Char => S::leaf("primitive_type", "char"),
        ValueType::Never => S::leaf("never_type", "!"),
        ValueType::String => S::leaf("type_identifier", "String"),
        ValueType::Bytes => S::node(
            "generic_type",
            vec![
                S::leaf("type_identifier", "Vec").at("type"),
                S::node(
                    "type_arguments",
                    vec![tok("<"), S::leaf("primitive_type", "u8"), tok(">")],
                )
                .at("type_arguments"),
            ],
        ),
        ValueType::Complex { format } => {
            let f = match format {
                uast_semantic::FloatFormat::F32 => "f32",
                uast_semantic::FloatFormat::F64 => "f64",
                other => bail!("{other:?} complex numbers have no stable Rust primitive"),
            };
            S::node(
                "tuple_type",
                vec![
                    tok("("),
                    S::leaf("primitive_type", f),
                    tok(","),
                    S::leaf("primitive_type", f),
                    tok(")"),
                ],
            )
        }
        ValueType::TypeParam(idx) => S::leaf("type_identifier", format!("T{idx}")),
        ValueType::Integer => scoped_type(&["num_bigint", "BigInt"]),
        ValueType::Float16
        | ValueType::Float128
        | ValueType::Decimal { .. }
        | ValueType::FloatVector { .. }
        | ValueType::Aggregate(_)
        | ValueType::Reference(_)
        | ValueType::Dynamic => {
            bail!("{t:?} values have no Rust form in this lowering")
        }
    })
}

/// The width of the Rust primitive that holds a `bits`-bit integer: the
/// narrowest of 8, 16, 32, 64 and 128 bits that fits it.
fn holder(bits: u16) -> Result<u16> {
    match [8, 16, 32, 64, 128].into_iter().find(|w| *w >= bits) {
        Some(width) if bits > 0 => Ok(width),
        _ => bail!("a {bits}-bit integer has no Rust primitive type"),
    }
}

/// The Rust primitive (`u8`, `i32`, ...) that holds a `bits`-bit integer. A
/// width between the primitives (a 1-bit flag, a 24-bit field) is held in the
/// next wider one, kept extended from its own width (see `Lowerer::wrap`).
fn primitive(bits: u16, signedness: Signedness) -> Result<String> {
    let sign = if signedness == Signedness::Signed {
        "i"
    } else {
        "u"
    };
    Ok(format!("{sign}{}", holder(bits)?))
}

fn bytes(t: ValueType) -> Result<u64> {
    Ok(match t {
        ValueType::Fixed { bits, .. } if holder(bits)? == bits => u64::from(bits) / 8,
        ValueType::Fixed { bits, .. } => bail!("a {bits}-bit integer is not held in memory"),
        ValueType::Pointer | ValueType::Float => 8,
        ValueType::Float32 => 4,
        _ => bail!("{t:?} values are not held in memory"),
    })
}

pub(crate) fn paren(e: S) -> S {
    S::node("parenthesized_expression", vec![tok("("), e, tok(")")])
}

/// Wraps an operand that would otherwise bind differently.
pub(crate) fn operand(e: S) -> S {
    if matches!(
        e.kind.as_str(),
        "binary_expression"
            | "unary_expression"
            | "type_cast_expression"
            | "unsafe_block"
            | "block"
            // A struct written out is no operand where a condition is.
            | "struct_expression"
    ) {
        paren(e)
    } else {
        e
    }
}

pub(crate) fn arguments(args: Vec<S>) -> S {
    let mut children = vec![tok("(")];
    for (i, a) in args.into_iter().enumerate() {
        if i > 0 {
            children.push(tok(","));
        }
        children.push(a);
    }
    children.push(tok(")"));
    S::node("arguments", children).at("arguments")
}

pub(crate) fn method(receiver: S, name: &str, args: Vec<S>) -> S {
    S::node(
        "call_expression",
        vec![
            S::node(
                "field_expression",
                vec![
                    operand(receiver).at("value"),
                    tok("."),
                    S::leaf("field_identifier", name).at("field"),
                ],
            )
            .at("function"),
            arguments(args),
        ],
    )
}

/// `path::name` for a path of identifiers.
pub(crate) fn scoped(path: &[&str]) -> S {
    let mut node = if path[0] == "crate" {
        S::leaf("crate", "crate")
    } else {
        S::leaf("identifier", path[0])
    };
    for part in &path[1..] {
        node = S::node(
            "scoped_identifier",
            vec![
                node.at("path"),
                tok("::"),
                S::leaf("identifier", *part).at("name"),
            ],
        );
    }
    node
}

/// `path::Name` for a type reached by a path of identifiers.
pub(crate) fn scoped_type(path: &[&str]) -> S {
    let (name, before) = path.split_last().expect("a type has a name");
    S::node(
        "scoped_type_identifier",
        vec![
            scoped(before).at("path"),
            tok("::"),
            S::leaf("type_identifier", *name).at("name"),
        ],
    )
}

pub(crate) fn call(function: S, args: Vec<S>) -> S {
    S::node(
        "call_expression",
        vec![function.at("function"), arguments(args)],
    )
}

/// `crate::name`, a path to an item at the crate root.
pub(crate) fn crate_item(name: &str) -> S {
    S::node(
        "scoped_identifier",
        vec![
            S::leaf("crate", "crate").at("path"),
            tok("::"),
            S::leaf("identifier", name.to_string()).at("name"),
        ],
    )
}

/// `pub(crate)`, the narrowest visibility that reaches every module of the
/// crate.
pub(crate) fn crate_visibility() -> S {
    S::node(
        "visibility_modifier",
        vec![tok("pub"), tok("("), S::leaf("crate", "crate"), tok(")")],
    )
}

/// A name no function, global or declaration of the program takes.
pub(crate) fn unique_internal_name(program: &Program, base: &str) -> String {
    let taken = |name: &str| {
        program.functions.iter().any(|f| f.name == name)
            || program.globals.iter().any(|g| g.name == name)
            || program.declarations.iter().any(|d| d.name == name)
    };
    let mut name = base.to_string();
    while taken(&name) {
        name.push('_');
    }
    name
}

/// A crate-root module name no function, global, declaration or module of the
/// program takes.
fn unique_module_name(program: &Program, base: &str) -> String {
    let taken = |name: &str| {
        program.modules.iter().any(|m| m.name == name)
            || program.functions.iter().any(|f| f.name == name)
            || program.globals.iter().any(|g| g.name == name)
            || program.declarations.iter().any(|d| d.name == name)
    };
    let mut name = base.to_string();
    while taken(&name) {
        name.push('_');
    }
    name
}

/// `static __UAST_STARTUP_STARTED: AtomicBool = AtomicBool::new(false);`.
fn startup_static_item(name: &str) -> S {
    S::node(
        "static_item",
        vec![
            tok("static"),
            S::leaf("identifier", name.to_string()).at("name"),
            tok(":"),
            scoped_type(&["std", "sync", "atomic", "AtomicBool"]).at("type"),
            tok("="),
            call(
                scoped(&["std", "sync", "atomic", "AtomicBool", "new"]),
                vec![S::node("boolean_literal", vec![tok("false")])],
            )
            .at("value"),
            tok(";"),
        ],
    )
}

/// A module-local `pub(crate) fn` forcing a private runtime global's lock.
/// The helper is emitted in the global's own module, so the global's name
/// resolves there directly.
fn force_helper_item(name: &str, global_rust: &str) -> S {
    let guard = S::node(
        "reference_expression",
        vec![
            tok("&"),
            S::leaf("identifier", global_rust.to_string()).at("value"),
        ],
    );
    let body = block(vec![statement(call(
        scoped(&["std", "sync", "LazyLock", "force"]),
        vec![guard],
    ))]);
    let visibility = S::node(
        "visibility_modifier",
        vec![tok("pub"), tok("("), S::leaf("crate", "crate"), tok(")")],
    );
    S::node(
        "function_item",
        vec![
            visibility,
            tok("fn"),
            S::leaf("identifier", name.to_string()).at("name"),
            S::node("parameters", vec![tok("("), tok(")")]).at("parameters"),
            body.at("body"),
        ],
    )
}

pub(crate) fn cast(value: S, to: S) -> S {
    S::node(
        "type_cast_expression",
        vec![operand(value).at("value"), tok("as"), to.at("type")],
    )
}

fn binary_node(left: S, op: &str, right: S) -> S {
    S::node(
        "binary_expression",
        vec![
            operand(left).at("left"),
            tok(op).at("operator"),
            operand(right).at("right"),
        ],
    )
}

fn unsafe_block(e: S) -> S {
    S::node(
        "unsafe_block",
        vec![tok("unsafe"), S::node("block", vec![tok("{"), e, tok("}")])],
    )
}

fn integer(value: &str, suffix: &str) -> S {
    S::leaf("integer_literal", format!("{value}{suffix}"))
}

/// A string literal whose value is `text`.
pub(crate) fn string_literal(text: &str) -> S {
    S::node(
        "string_literal",
        vec![
            tok("\""),
            S::leaf("string_content", text.escape_default().to_string()),
            tok("\""),
        ],
    )
}

pub(crate) fn statement(e: S) -> S {
    let block_like = matches!(
        e.kind.as_str(),
        "if_expression"
            | "while_expression"
            | "for_expression"
            | "match_expression"
            | "unsafe_block"
            | "block"
            | "loop_expression"
    );
    if block_like {
        S::node("expression_statement", vec![e])
    } else {
        S::node("expression_statement", vec![e, tok(";")])
    }
}

pub(crate) fn block(statements: Vec<S>) -> S {
    let mut children = vec![tok("{")];
    children.extend(statements);
    children.push(tok("}"));
    S::node("block", children)
}

pub(crate) fn label(name: &str) -> S {
    S::node("label", vec![tok("'"), S::leaf("identifier", name)])
}

/// Whether a function's body loads or stores, or calls one of `unsafe_functions`.
fn touches_memory(body: &[Statement], unsafe_functions: &HashSet<String>) -> bool {
    fn expression(e: &Expression, u: &HashSet<String>) -> bool {
        match &e.kind {
            // A call through an address, volatile load, or atomic op touches memory.
            K::Load { .. }
            | K::VolatileLoad { .. }
            | K::Atomic { .. }
            | K::CallAddress { .. } => true,
            K::FunctionAddress { .. } => false,
            K::Call {
                function,
                arguments,
            } => u.contains(function) || arguments.iter().any(|a| expression(a, u)),
            K::Binary { left, right, .. } => expression(left, u) || expression(right, u),
            K::Unary { operand, .. } => expression(operand, u),
            K::Convert { value, .. }
            | K::Length { value, .. }
            | K::Own { value, .. }
            | K::Target { reference: value } => expression(value, u),
            K::Repeat { value, count, .. } | K::Resize { value, count, .. } => {
                expression(value, u) || expression(count, u)
            }
            K::New { fields, .. } => fields.iter().any(|(_, v)| expression(v, u)),
            K::Sequence { elements, .. } => elements.iter().any(|v| expression(v, u)),
            K::Literal(_) | K::Name(_) | K::Zero(_) | K::Text { .. } => false,
            K::Field { value, .. } => expression(value, u),
            K::Index { value, index } => expression(value, u) || expression(index, u),
            K::Record { fields, .. } => fields.iter().any(|(_, v)| expression(v, u)),
            K::Array { elements, .. } => elements.iter().any(|(_, v)| expression(v, u)),
            K::Address(place) | K::Measure { place, .. }
        | K::Count { place, .. } | K::Duplicate { place, .. }
        | K::Move { place } | K::Borrow { place, .. } => place.path.iter().any(|step| {
                matches!(step, uast_semantic::Projection::Index(index) if expression(index, u))
            }),
            K::Conditional {
                condition,
                then_value,
                else_value,
            } => expression(condition, u) || expression(then_value, u) || expression(else_value, u),
            K::CheckedBinary { left, right, .. } => expression(left, u) || expression(right, u),
            K::CheckedUnary { operand, .. } => expression(operand, u),
            K::Variant { fields, .. } => fields.iter().any(|(_, v)| expression(v, u)),
            K::Some { value, .. }
            | K::Share { value, .. }
            | K::CloneRef { reference: value }
            | K::Downgrade { reference: value, .. }
            | K::Upgrade { reference: value, .. }
            | K::CellNew { value, .. }
            | K::CellGet { cell: value }
            | K::IsInstance { value, .. }
            | K::Downcast { value, .. }
            | K::Await { future: value }
            | K::Yield { value }
            | K::Join { handle: value }
            | K::Receive { channel: value, .. }
            | K::ContainerLen { container: value, .. } => expression(value, u),
            K::None { .. } | K::Closure { .. } | K::ChannelNew { .. } => false,
            K::CallValue { callee, arguments }
            | K::Spawn {
                callee, arguments, ..
            } => expression(callee, u) || arguments.iter().any(|a| expression(a, u)),
            K::CellSet { cell: a, value: b }
            | K::Send {
                channel: a,
                value: b,
            }
            | K::MapGet { map: a, key: b, .. }
            | K::MapContains {
                container: a,
                key: b,
            } => expression(a, u) || expression(b, u),
            K::TypedTuple { elements, .. } | K::SetLiteral { elements, .. } => {
                elements.iter().any(|v| expression(v, u))
            }
            K::TypedMap { entries, .. } => entries
                .iter()
                .any(|(k, v)| expression(k, u) || expression(v, u)),
            // `check` rejects dynamic expressions before lowering; assume the worst.
            K::Map { .. }
            | K::Tuple { .. }
            | K::Function { .. }
            | K::Invoke { .. }
            | K::Slice { .. }
            | K::Import { .. }
            | K::Namespace { .. }
            | K::Class { .. }
            | K::Bound { .. }
            | K::Assign { .. } => true,
        }
    }
    body.iter().any(|s| match s {
        Statement::Store { .. } => true,
        Statement::Let { value, .. }
        | Statement::Assign { value, .. }
        | Statement::Return { value }
        | Statement::Evaluate { value } => expression(value, unsafe_functions),
        Statement::Push { list, value } => {
            expression(list, unsafe_functions) || expression(value, unsafe_functions)
        }
        Statement::Set { place, value, .. } => {
            expression(value, unsafe_functions)
                || place.path.iter().any(|step| {
                    matches!(step, uast_semantic::Projection::Index(index) if expression(index, unsafe_functions))
                })
        }
        Statement::If {
            condition,
            then_body,
            else_body,
        } => {
            expression(condition, unsafe_functions)
                || touches_memory(then_body, unsafe_functions)
                || touches_memory(else_body, unsafe_functions)
        }
        Statement::While {
            condition, body, ..
        } => expression(condition, unsafe_functions) || touches_memory(body, unsafe_functions),
        Statement::Print { values } => values.iter().any(|v| expression(v, unsafe_functions)),
        Statement::Assert { condition } => expression(condition, unsafe_functions),
        _ => false,
    })
}

/// `to_le_bytes` / `from_be_bytes` and so on. One byte has no order; `le` is used.
fn order_method(order: Option<ByteOrder>, direction: &str) -> &'static str {
    let big = matches!(order, Some(ByteOrder::Big));
    match (direction, big) {
        ("to", false) => "to_le_bytes",
        ("to", true) => "to_be_bytes",
        (_, false) => "from_le_bytes",
        (_, true) => "from_be_bytes",
    }
}

/// `::<[u8; N]>` type arguments.
fn byte_array_arguments(size: u64) -> S {
    S::node(
        "type_arguments",
        vec![
            tok("<"),
            S::node(
                "array_type",
                vec![
                    tok("["),
                    S::leaf("primitive_type", "u8").at("element"),
                    tok(";"),
                    S::leaf("integer_literal", size.to_string()).at("length"),
                    tok("]"),
                ],
            ),
            tok(">"),
        ],
    )
    .at("type_arguments")
}

/// Lints the generated code trips by construction: every variable and
/// parameter is `mut` (C lets any be assigned), operands are parenthesized,
/// and loops are labeled.
const ALLOWED_LINTS: &[&str] = &[
    "unused_mut",
    "unused_parens",
    "unused_labels",
    "unused_unsafe",
    "unused_variables",
    "unused_assignments",
    "unreachable_code",
    "dead_code",
    "while_true",
    "non_snake_case",
    "non_upper_case_globals",
    "unused_braces",
    "non_camel_case_types",
];

fn allow_attribute() -> S {
    let mut tree = vec![tok("(")];
    for (i, lint) in ALLOWED_LINTS.iter().enumerate() {
        if i > 0 {
            tree.push(tok(","));
        }
        tree.push(S::leaf("identifier", *lint));
    }
    tree.push(tok(")"));
    S::node(
        "inner_attribute_item",
        vec![
            tok("#"),
            tok("!"),
            tok("["),
            S::node(
                "attribute",
                vec![
                    S::leaf("identifier", "allow"),
                    S::node("token_tree", tree).at("arguments"),
                ],
            ),
            tok("]"),
        ],
    )
}

/// The crate for a program: a binary when it has an entry point, else a library.
pub fn lower(program: &Program, shape: &Shape<'_>, package: &str) -> Result<Crate> {
    Ok(lower_report(program, shape, package)?.0)
}

/// [`lower`] that also reports the implicit exception payload types and
/// nested foreign exceptions of the crate it lowered.
pub fn lower_report(
    program: &Program,
    shape: &Shape<'_>,
    package: &str,
) -> Result<(Crate, ExceptionReport)> {
    // A function defined elsewhere is called through `extern "C"`, which
    // Rust cannot check: every call to one is unsafe.
    let mut unsafe_functions: HashSet<String> = program
        .functions
        .iter()
        .filter(|f| {
            f.parameters
                .iter()
                .any(|p| p.value_type == ValueType::Pointer)
        })
        .map(|f| f.name.clone())
        .chain(
            program
                .declarations
                .iter()
                .filter(|d| d.kind.is_function())
                .map(|d| d.name.clone()),
        )
        .collect();
    loop {
        let before = unsafe_functions.len();
        for f in &program.functions {
            if touches_memory(&f.body, &unsafe_functions) {
                unsafe_functions.insert(f.name.clone());
            }
        }
        if unsafe_functions.len() == before {
            break;
        }
    }
    let names = aggregates::Names::of(program)?;
    let by_path = members::called_by_path(program, &names)?;
    let module_paths = modules::module_paths(program, &names.kept)?;
    let thread_managed = lowerer::thread_managed_types(program);
    let tls_globals: HashSet<String> = program
        .globals
        .iter()
        .filter(|g| {
            program
                .global_meta
                .get(&g.name)
                .is_some_and(|m| m.storage == uast_semantic::StorageClass::ThreadLocal)
        })
        .map(|g| g.name.clone())
        .collect();
    let runtime_globals: HashSet<String> = program
        .globals
        .iter()
        .filter(|g| {
            program
                .global_meta
                .get(&g.name)
                .is_some_and(|m| matches!(m.init_order, uast_semantic::GlobalInit::Runtime { .. }))
        })
        .map(|g| g.name.clone())
        .collect();
    let mutable_runtime_globals = lowerer::global_written(program, &runtime_globals);
    let mut runtime_order: Vec<String> = program
        .globals
        .iter()
        .filter(|g| {
            runtime_globals.contains(&g.name)
                && match shape.externals {
                    Some(externals) => match externals.globals.get(&g.name) {
                        Some(owner) => externals.dependencies.contains(owner),
                        None => true,
                    },
                    None => true,
                }
        })
        .map(|g| g.name.clone())
        .collect();
    runtime_order.sort_by_key(|name| {
        match program.global_meta.get(name).map(|meta| meta.init_order) {
            Some(uast_semantic::GlobalInit::Runtime { priority }) => priority,
            _ => 0,
        }
    });
    let startup_function =
        (!runtime_order.is_empty()).then(|| unique_internal_name(program, "__uast_startup"));
    let uses_runtime_type = lowerer::uses_runtime_type(program);
    let mut result_functions: HashMap<String, Option<ValueType>> = program
        .functions
        .iter()
        .filter_map(|f| {
            let declared = program
                .function_meta
                .get(&f.name)
                .and_then(|m| m.effects.throws);
            if declared.is_some() || lowerer::contains_typed(&f.body) {
                Some((f.name.clone(), declared))
            } else {
                None
            }
        })
        .collect();
    loop {
        let fallible: HashSet<String> = result_functions.keys().cloned().collect();
        let mut added = false;
        for f in &program.functions {
            if !result_functions.contains_key(&f.name) && lowerer::calls_any(&f.body, &fallible) {
                result_functions.insert(f.name.clone(), None);
                added = true;
            }
        }
        if !added {
            break;
        }
    }
    let foreign_exceptions = shape
        .externals
        .and_then(|externals| {
            let crate_name = externals.crate_name.as_deref()?;
            externals.exception_children.get(crate_name)
        })
        .cloned()
        .unwrap_or_default();
    let mut lowerer = Lowerer {
        program,
        names,
        signatures: program
            .functions
            .iter()
            .map(|f| (f.name.as_str(), f))
            .collect(),
        declared: program
            .declarations
            .iter()
            .map(|d| (d.name.as_str(), d))
            .collect(),
        unsafe_functions,
        scopes: vec![],
        simd: shape.simd,
        uses_simd: std::cell::Cell::new(false),
        needs_simd_level: std::cell::Cell::new(false),
        uses_text_element: std::cell::Cell::new(false),
        uses_defer: std::cell::Cell::new(false),
        defer_counter: std::cell::Cell::new(0),
        try_counter: std::cell::Cell::new(0),
        current_return_type: ValueType::Unit,
        in_try_closure: false,
        current_returns_result: false,
        current_declared_throws: None,
        result_functions,
        exception_types: std::cell::RefCell::new(vec![]),
        foreign_exceptions: std::cell::RefCell::new(foreign_exceptions),
        module_paths,
        thread_managed,
        promoted: HashSet::new(),
        generator_mode: false,
        uses_runtime_type,
        uses_integer: std::cell::Cell::new(false),
        uses_floor_div: std::cell::Cell::new(false),
        uses_floor_mod: std::cell::Cell::new(false),
        floor_div_helper: unique_internal_name(program, "__uast_floor_div"),
        floor_mod_helper: unique_internal_name(program, "__uast_floor_mod"),
        uses_python_float: std::cell::Cell::new(false),
        python_float_module: unique_module_name(program, "__uast_float_runtime"),
        tls_globals,
        runtime_globals,
        mutable_runtime_globals,
        startup_function,
        generator_bindings: vec![],
        generator_fields: vec![],
        generator_fields_used: HashSet::new(),
        generator_optional_fields: HashSet::new(),
        generator_defer_fields: vec![],
        addressed: addressed::addressed(program),
        positions: shape.positions,
        externals: shape.externals,
        members: program
            .members
            .iter()
            .map(|m| (m.function.as_str(), m))
            .collect(),
        receivers: HashSet::new(),
        by_path,
        receiver: None,
        methods: program.interface_methods(),
        implemented: program.implementation_index(),
        lent: HashSet::new(),
        owners: uast_semantic::Owners::new(program),
        with_members: program.members.iter().map(|m| m.of).collect(),
    };
    let binary = shape.entry.is_some();
    // The functions, and the members of each record. A member that
    // lowers to more than one item (one that chooses its instructions
    // when the program runs) is written as a function instead, and the
    // rest again, since calls of it are written differently.
    let (functions, mut members) = loop {
        let mut receivers = HashSet::new();
        for f in &program.functions {
            if lowerer.takes_self(f)? {
                receivers.insert(f.name.clone());
            }
        }
        lowerer.receivers = receivers;
        let mut functions = vec![];
        let mut members: HashMap<usize, Vec<S>> = HashMap::new();
        let mut outside = vec![];
        for f in &program.functions {
            if lowerer
                .externals
                .is_some_and(|externals| externals.functions.contains_key(&f.name))
            {
                continue;
            }
            let member = lowerer.members.get(f.name.as_str()).copied();
            let name = lowerer
                .names
                .identifier(member.map_or(&f.name, |m| &m.name))?;
            if binary && member.is_none() && name == "main" {
                bail!(
                    "a function named `main` other than the entry point cannot be kept in a binary"
                );
            }
            // A member of a module-scoped record is written inside that
            // module's `impl`; a member private at the crate root would stay
            // private to the module, so a root caller could not reach
            // `crate::m::Thing::get`. Derive its visibility from the record's
            // module instead.
            let module_record = member.is_some_and(|m| lowerer.type_module(m.of).is_some());
            let public = (!binary && shape.exported.contains(&f.name)) || module_record;
            let module = lowerer.function_module(&f.name);
            let lowered = lowerer.function(f, public, &name)?;
            match member {
                Some(member) if lowered.len() == 1 => members
                    .entry(member.of.0 as usize)
                    .or_default()
                    .extend(lowered),
                Some(_) => outside.push(f.name.as_str()),
                None => functions.extend(lowered.into_iter().map(|item| (module, item))),
            }
        }
        if outside.is_empty() {
            break (functions, members);
        }
        for name in outside {
            lowerer.members.remove(name);
        }
    };
    // What follows is outside every function: no parameter or variable
    // of the last one lowered hides a global there.
    lowerer.scopes.clear();
    lowerer.receiver = None;
    lowerer.lent.clear();
    let mut by_module: HashMap<Option<usize>, Vec<S>> = HashMap::new();
    for (module, item) in functions {
        by_module.entry(module).or_default().push(item);
    }
    let mut items = vec![allow_attribute()];
    if let Some(exception_enum) = exception_enum_item(&lowerer)? {
        items.push(exception_enum);
    }
    for (module, item) in lowerer.type_items(&mut members)? {
        by_module.entry(module).or_default().push(item);
    }
    for (module, item) in lowerer.interface_items()? {
        by_module.entry(module).or_default().push(item);
    }
    for (module, item) in lowerer.global_items()? {
        by_module.entry(module).or_default().push(item);
    }
    items.extend(lowerer.declaration_items()?);
    if lowerer.uses_text_element.get() {
        items.push(lowerer.text_element_item());
    }
    if lowerer.uses_defer.get() {
        items.extend(lowerer.defer_items());
    }
    let mut startup_in_main = vec![];
    if let Some(startup_name) = lowerer.startup_function.clone() {
        let static_name = unique_internal_name(program, "__UAST_STARTUP_STARTED");
        items.push(startup_static_item(&static_name));
        let condition = method(
            S::leaf("identifier", static_name),
            "swap",
            vec![
                S::node("boolean_literal", vec![tok("true")]),
                scoped(&["std", "sync", "atomic", "Ordering", "SeqCst"]),
            ],
        );
        let mut body = vec![statement(if_expr(
            condition,
            block(vec![statement(S::node(
                "return_expression",
                vec![tok("return")],
            ))]),
            None,
        ))];
        for (index, name) in runtime_order.iter().enumerate() {
            let (rust, _) = &lowerer.names.globals[name];
            let foreign = lowerer
                .externals
                .is_some_and(|externals| externals.globals.contains_key(name));
            if !foreign && let Some(module) = lowerer.global_module(name) {
                let helper = unique_internal_name(program, &format!("__uast_force_global_{index}"));
                let helper_item = force_helper_item(&helper, rust);
                by_module.entry(Some(module)).or_default().push(helper_item);
                let path = lowerer.module_qualified(module, &helper);
                body.push(statement(call(path, vec![])));
            } else {
                let path = lowerer.global_reference(name, rust);
                let guard = S::node("reference_expression", vec![tok("&"), path.at("value")]);
                body.push(statement(call(
                    scoped(&["std", "sync", "LazyLock", "force"]),
                    vec![guard],
                )));
            }
        }
        items.push(S::node(
            "function_item",
            vec![
                tok("fn"),
                S::leaf("identifier", startup_name.clone()).at("name"),
                S::node("parameters", vec![tok("("), tok(")")]).at("parameters"),
                block(body).at("body"),
            ],
        ));
        startup_in_main.push(statement(call(crate_item(&startup_name), vec![])));
    }
    if let Some(entry) = shape.entry {
        let entry_function = lowerer
            .signatures
            .get(entry)
            .with_context(|| format!("entry point `{entry}` is not defined"))?;
        if entry_function.return_type
            != (ValueType::Fixed {
                bits: 32,
                signedness: Signedness::Signed,
            })
        {
            bail!("entry point must return a 32-bit int");
        }
        let mut run = call(lowerer.callee(entry)?, vec![]);
        if lowerer.unsafe_functions.contains(entry) {
            run = unsafe_block(run);
        }
        if lowerer.result_functions.contains_key(entry) {
            run = method(run, "unwrap_or", vec![integer("1", "i32")]);
        }
        // The process exit status is what C's main returned.
        let mut main_body = startup_in_main;
        main_body.push(statement(call(
            scoped(&["std", "process", "exit"]),
            vec![run],
        )));
        let body = block(main_body);
        items.push(S::node(
            "function_item",
            vec![
                tok("fn"),
                S::leaf("identifier", "main").at("name"),
                S::node("parameters", vec![tok("("), tok(")")]).at("parameters"),
                body.at("body"),
            ],
        ));
    }
    if lowerer.uses_integer.get() {
        if lowerer.uses_floor_div.get() {
            let helper = lowerer.floor_div_helper.clone();
            items.push(lowerer.integer_floor_div_item(&helper)?);
        }
        if lowerer.uses_floor_mod.get() {
            let helper = lowerer.floor_mod_helper.clone();
            items.push(lowerer.integer_floor_mod_item(&helper)?);
        }
    }
    if lowerer.uses_python_float.get() {
        let module = lowerer.python_float_module.clone();
        items.push(lowerer.python_float_item(&module)?);
    }
    let mut items = lowerer.module_tree_items(items, by_module)?;
    let root = if binary { "src/main.rs" } else { "src/lib.rs" };
    let mut manifest = format!(
        "[package]\nname = {package:?}\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\n"
    );
    if lowerer.uses_integer.get() {
        manifest.push_str("num-bigint = \"0.4\"\n");
    }
    if lowerer.uses_system_constants() {
        // The system's constants, by the names its C headers give them.
        manifest.push_str("libc = \"0.2\"\n");
    }
    if lowerer.uses_simd.get() {
        // Lane-wise operations on vectors, as the target's SIMD instructions.
        manifest.push_str(shape.simd.dependency());
        manifest.push('\n');
        if shape.simd == crate::SimdBackend::FearlessSimd {
            // Its vector operations are methods of the traits its prelude holds.
            items.insert(1, vectors::prelude_import());
        }
    }
    let report = ExceptionReport {
        types: lowerer.exception_types.borrow().clone(),
        foreign: lowerer.foreign_exceptions.borrow().clone(),
    };
    Ok((
        Crate {
            name: package.into(),
            files: vec![
                ("Cargo.toml".into(), FileContent::Text(manifest)),
                (
                    root.into(),
                    FileContent::Rust(S::node("source_file", items)),
                ),
            ],
        },
        report,
    ))
}

/// The crate-level exception enum carrying every payload type that can be
/// raised by a function without a declared `throws` type, and every foreign
/// crate's exception enum this crate propagates.
fn exception_enum_item(lowerer: &Lowerer<'_>) -> Result<Option<S>> {
    let types = lowerer.exception_types.borrow().clone();
    let foreign = lowerer.foreign_exceptions.borrow().clone();
    if types.is_empty() && foreign.is_empty() {
        return Ok(None);
    }
    let mut specs: Vec<(String, S)> = Vec::new();
    for ty in &types {
        specs.push((exception_variant_name(*ty), lowerer.ty(*ty)?));
    }
    for alias in &foreign {
        let path = [alias.as_str(), "__UastException"];
        specs.push((foreign_exception_variant(alias), scoped_type(&path)));
    }
    specs.sort_by(|left, right| left.0.cmp(&right.0));
    let mut variants = vec![tok("{")];
    for (index, (name, ty)) in specs.iter().enumerate() {
        if index > 0 {
            variants.push(tok(","));
        }
        variants.push(S::node(
            "enum_variant",
            vec![
                S::leaf("identifier", name.clone()).at("name"),
                S::node(
                    "field_declaration_list",
                    vec![
                        tok("{"),
                        S::node(
                            "field_declaration",
                            vec![
                                S::leaf("field_identifier", "value").at("name"),
                                tok(":"),
                                ty.clone().at("type"),
                            ],
                        ),
                        tok("}"),
                    ],
                )
                .at("body"),
            ],
        ));
    }
    variants.push(tok("}"));
    Ok(Some(S::node(
        "enum_item",
        vec![
            S::node("visibility_modifier", vec![tok("pub")]),
            tok("enum"),
            S::leaf("type_identifier", "__UastException").at("name"),
            S::node("enum_variant_list", variants).at("body"),
        ],
    )))
}
