//! Renders a program of the semantic IR's dynamic layer as Rust that runs
//! on the evaluator's runtime (`uast-eval`).
//!
//! The Rust does, statement by statement, what `uast_eval::Interpreter`
//! does with the same program, by calling the same operations on the same
//! scopes and values. So the program behaves compiled as it does
//! evaluated: what it prints, what it binds, and where its errors say they
//! came from. Variables stay in the evaluator's scopes, found by name, so
//! closures, class bodies and code that reads its own variables need
//! nothing more.
//!
//! The module that comes out has one Rust function for each body: the
//! program's top level, each of its functions, each parameter's default,
//! and each block that must be able to leave on its own (the parts of a
//! `try`, a class's body). Its `code()` gives them to the runtime as a
//! `uast_eval::Code`.
//!
//! No function grows with the program, though. Built without
//! optimization, a function's frame holds what every statement in it
//! needs at once, so a long body is divided: its statements go in runs to
//! functions of their own (`block_N`), an expression of many parts to a
//! function for its value (`value_N`), the elements of a long literal or
//! call to functions that each add a run of them (`part_N`), handlers past
//! what one function asks to the next (`handle_N`), and a long list of
//! functions to those that hand them to the runtime (`functions_N`). What
//! is divided is divided again while it is still too much, so a function
//! calls a bounded number of others. The runtime runs each part on more
//! stack when little is left.
//!
//! An expression with parts is a Rust block that binds each part before
//! the operation on them, since every operation borrows the interpreter;
//! what a block binds is dropped where the block ends, as the evaluator
//! drops what it evaluated. Each operation that can fail is told where the
//! expression it belongs to is in its file, as the evaluator notes for
//! each expression an error leaves.

use crate::crate_lowering::{block, call, cast, label, method, scoped, statement, tok};
use crate::failure::Result;
use crate::rust_crate::{Crate, FileContent, Syntax as S};
use uast_semantic::Program;

mod enclosing;
mod renderer;
#[cfg(test)]
mod tests;
pub(crate) mod weight;

use renderer::Renderer;

/// The Rust module for `program`, as a `source_file`.
pub fn module(program: &Program) -> Result<S> {
    Renderer::new(program).module()
}

/// The Rust module for `program` as source text, which parses back to the
/// syntax tree that was built for it.
pub fn source(program: &Program) -> Result<String> {
    let krate = Crate {
        name: "module".into(),
        files: vec![("module.rs".into(), FileContent::Rust(module(program)?))],
    };
    let files = crate::rust_crate::render(&krate.tree()?)?;
    Ok(files
        .into_iter()
        .map(|(_, text)| text)
        .next()
        .unwrap_or_default())
}

/// Runs `f`, which goes into what a program nests in something else, on
/// more stack when little is left: a program nests as deeply as it likes.
fn deeper<R>(f: impl FnOnce() -> R) -> R {
    stacker::maybe_grow(256 * 1024, 4 * 1024 * 1024, f)
}

fn id(name: &str) -> S {
    S::leaf("identifier", name)
}

fn type_id(name: &str) -> S {
    S::leaf("type_identifier", name)
}

/// The text between a literal's quotes: `plain` characters as they are,
/// every other as the escape `escape` gives for it.
fn quoted<T: Copy>(
    open: S,
    characters: impl Iterator<Item = T>,
    plain: impl Fn(T) -> Option<char>,
    escape: impl Fn(T) -> String,
) -> S {
    let mut children = vec![open];
    let mut run = String::new();
    for c in characters {
        match plain(c) {
            Some(c) => run.push(c),
            None => {
                if !run.is_empty() {
                    children.push(S::leaf("string_content", std::mem::take(&mut run)));
                }
                children.push(S::leaf("escape_sequence", escape(c)));
            }
        }
    }
    if !run.is_empty() {
        children.push(S::leaf("string_content", run));
    }
    children.push(tok("\""));
    S::node("string_literal", children)
}

/// `"text"`.
fn string(text: &str) -> S {
    quoted(
        tok("\""),
        text.chars(),
        |c| (matches!(c, ' '..='~') && c != '"' && c != '\\').then_some(c),
        |c| match c {
            '"' => "\\\"".into(),
            '\\' => "\\\\".into(),
            '\n' => "\\n".into(),
            '\r' => "\\r".into(),
            '\t' => "\\t".into(),
            other => format!("\\u{{{:x}}}", u32::from(other)),
        },
    )
}

/// `b"bytes"`.
fn byte_string(bytes: &[u8]) -> S {
    // The opening quote of a byte string is the same token as a string's.
    let open = S {
        text: Some("b\"".into()),
        ..tok("\"")
    };
    quoted(
        open,
        bytes.iter().copied(),
        |b| (matches!(b, b' '..=b'~') && b != b'"' && b != b'\\').then_some(char::from(b)),
        |b| format!("\\x{b:02x}"),
    )
}

fn negated(value: S) -> S {
    S::node("unary_expression", vec![tok("-"), value])
}

fn int(value: i128) -> S {
    let digits = S::leaf("integer_literal", value.unsigned_abs().to_string());
    if value < 0 { negated(digits) } else { digits }
}

fn float(value: f64) -> S {
    let literal = |f: f64| S::leaf("float_literal", format!("{f:?}"));
    let quotient = |n: f64| {
        S::node(
            "binary_expression",
            vec![
                literal(n).at("left"),
                tok("/").at("operator"),
                literal(0.0).at("right"),
            ],
        )
    };
    // No literal spells these.
    if value.is_nan() {
        return quotient(0.0);
    }
    let size = if value.is_infinite() {
        quotient(1.0)
    } else {
        literal(value.abs())
    };
    if value.is_sign_negative() {
        negated(size)
    } else {
        size
    }
}

fn boolean(value: bool) -> S {
    S::node(
        "boolean_literal",
        vec![tok(if value { "true" } else { "false" })],
    )
}

fn let_(name: &str, value: S) -> S {
    S::node(
        "let_declaration",
        vec![
            tok("let"),
            id(name).at("pattern"),
            tok("="),
            value.at("value"),
            tok(";"),
        ],
    )
}

fn let_mut(name: &str, value: S) -> S {
    S::node(
        "let_declaration",
        vec![
            tok("let"),
            S::leaf("mutable_specifier", "mut"),
            id(name).at("pattern"),
            tok("="),
            value.at("value"),
            tok(";"),
        ],
    )
}

/// `value?`.
fn try_(value: S) -> S {
    S::node("try_expression", vec![value, tok("?")])
}

fn reference(value: S) -> S {
    S::node("reference_expression", vec![tok("&"), value.at("value")])
}

fn reference_mut(value: S) -> S {
    S::node(
        "reference_expression",
        vec![
            tok("&"),
            S::leaf("mutable_specifier", "mut"),
            value.at("value"),
        ],
    )
}

fn not(value: S) -> S {
    S::node("unary_expression", vec![tok("!"), value])
}

fn ret(value: S) -> S {
    S::node("return_expression", vec![tok("return"), value])
}

fn if_(condition: S, then: S, otherwise: Option<S>) -> S {
    let mut children = vec![tok("if"), condition.at("condition"), then.at("consequence")];
    if let Some(otherwise) = otherwise {
        children.push(S::node("else_clause", vec![tok("else"), otherwise]).at("alternative"));
    }
    S::node("if_expression", children)
}

fn field(value: S, name: &str) -> S {
    S::node(
        "field_expression",
        vec![
            value.at("value"),
            tok("."),
            S::leaf("field_identifier", name).at("field"),
        ],
    )
}

/// `open a, b close`.
fn listed(kind: &str, open: &str, elements: Vec<S>, close: &str) -> S {
    let mut children = vec![tok(open)];
    for (at, element) in elements.into_iter().enumerate() {
        if at > 0 {
            children.push(tok(","));
        }
        children.push(element);
    }
    children.push(tok(close));
    S::node(kind, children)
}

/// `(a, b)`, of two elements or more.
fn tuple(elements: Vec<S>) -> S {
    listed("tuple_expression", "(", elements, ")")
}

fn array(elements: Vec<S>) -> S {
    listed("array_expression", "[", elements, "]")
}

fn some(value: S) -> S {
    call(id("Some"), vec![value])
}

fn none() -> S {
    id("None")
}

fn ok(value: S) -> S {
    call(id("Ok"), vec![value])
}

fn err(value: S) -> S {
    call(id("Err"), vec![value])
}

/// `name<arguments>`, a type.
fn generic(name: &str, arguments: Vec<S>) -> S {
    S::node(
        "generic_type",
        vec![
            type_id(name).at("type"),
            listed("type_arguments", "<", arguments, ">").at("type_arguments"),
        ],
    )
}

/// `&to`, a type.
fn reference_type(to: S) -> S {
    S::node("reference_type", vec![tok("&"), to.at("type")])
}

/// `&mut to`, a type.
fn reference_mut_type(to: S) -> S {
    S::node(
        "reference_type",
        vec![tok("&"), S::leaf("mutable_specifier", "mut"), to.at("type")],
    )
}

/// `()`, the value.
fn unit() -> S {
    S::node("unit_expression", vec![tok("("), tok(")")])
}

/// `()`, the type.
fn unit_type() -> S {
    S::node("unit_type", vec![tok("("), tok(")")])
}

/// `name[at] = value`.
fn assign_at(name: &str, at: u64, value: S) -> S {
    S::node(
        "assignment_expression",
        vec![
            S::node(
                "index_expression",
                vec![id(name), tok("["), int(at.into()), tok("]")],
            )
            .at("left"),
            tok("="),
            value.at("right"),
        ],
    )
}

fn function(name: &str, public: bool, parameters: Vec<(&str, S)>, returns: S, body: S) -> S {
    let parameters = parameters
        .into_iter()
        .map(|(name, of)| {
            S::node(
                "parameter",
                vec![id(name).at("pattern"), tok(":"), of.at("type")],
            )
        })
        .collect();
    let mut children = vec![];
    if public {
        children.push(S::node("visibility_modifier", vec![tok("pub")]));
    }
    children.extend([
        tok("fn"),
        id(name).at("name"),
        listed("parameters", "(", parameters, ")").at("parameters"),
        tok("->"),
        returns.at("return_type"),
        body.at("body"),
    ]);
    S::node("function_item", children)
}

/// `use path::{names};`.
fn use_names(path: &str, names: &[&str]) -> S {
    let names = names.iter().map(|name| id(name)).collect();
    S::node(
        "use_declaration",
        vec![
            tok("use"),
            S::node(
                "scoped_use_list",
                vec![
                    id(path).at("path"),
                    tok("::"),
                    listed("use_list", "{", names, "}").at("list"),
                ],
            )
            .at("argument"),
            tok(";"),
        ],
    )
}

/// `use a::b::c;`.
fn use_path(path: &[&str]) -> S {
    S::node(
        "use_declaration",
        vec![tok("use"), scoped(path).at("argument"), tok(";")],
    )
}

/// `'label: loop body`.
fn loop_(rust: &str, body: S) -> S {
    S::node(
        "loop_expression",
        vec![label(rust), tok(":"), tok("loop"), body.at("body")],
    )
}

/// `'label: while let Some(name) = value body`.
fn while_some(rust: &str, name: &str, value: S, body: S) -> S {
    S::node(
        "while_expression",
        vec![
            label(rust),
            tok(":"),
            tok("while"),
            S::node(
                "let_condition",
                vec![
                    tok("let"),
                    S::node(
                        "tuple_struct_pattern",
                        vec![id("Some").at("type"), tok("("), id(name), tok(")")],
                    )
                    .at("pattern"),
                    tok("="),
                    value.at("value"),
                ],
            )
            .at("condition"),
            body.at("body"),
        ],
    )
}

fn break_(rust: &str) -> S {
    S::node("break_expression", vec![tok("break"), label(rust)])
}

fn continue_(rust: &str) -> S {
    S::node("continue_expression", vec![tok("continue"), label(rust)])
}

/// A block that gives `tail` after `statements`. A tail that is itself a
/// block or an `if` is bound first: at the end of a block Rust reads one
/// as a statement.
fn giving(mut statements: Vec<S>, tail: S) -> S {
    let tail = if matches!(tail.kind.as_str(), "if_expression" | "block") {
        statements.push(let_("value", tail));
        id("value")
    } else {
        tail
    };
    statements.push(tail);
    block(statements)
}

/// `value` as the block of an `if` or `else` that gives it.
fn branch(value: S) -> S {
    if value.kind == "block" {
        value
    } else {
        giving(vec![], value)
    }
}
