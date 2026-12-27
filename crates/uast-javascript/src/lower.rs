//! Core ECMAScript into `uast-semantic`.
//!
//! JavaScript is dynamically typed, so a module runs on the semantic IR's
//! dynamic layer (`ValueType::Dynamic`) with [`JsHost`](crate::JsHost)
//! supplying the language's standard library and prototype chain.
//! [`lower_static`] recognizes the small subset whose types are provable from
//! the source alone (numeric functions) and lowers it to the static layer.

mod classes;
mod dynamic;
mod expressions;
mod static_forms;

use crate::JavaScriptLowerError;
use crate::intrinsic::JsIntrinsic;
use crate::javascript_ast::JavaScriptAst;
use crate::javascript_parser::JavaScriptParser;
use dynamic::Lowering;
use uast_core::Span;
use uast_semantic::{Argument, BinaryOp, Expression, ExpressionKind, Literal, Program, UnaryOp};

type R<T> = Result<T, JavaScriptLowerError>;

fn expr(kind: ExpressionKind) -> Expression {
    Expression::new(kind, Span::EMPTY)
}

fn name(text: &str) -> Expression {
    expr(ExpressionKind::Name(text.to_string()))
}

fn string(text: &str) -> Expression {
    expr(ExpressionKind::Literal(Literal::String(text.to_string())))
}

fn number(value: f64) -> Expression {
    expr(ExpressionKind::Literal(Literal::Float(format!(
        "{value:?}"
    ))))
}

fn boolean(value: bool) -> Expression {
    expr(ExpressionKind::Literal(Literal::Boolean(value)))
}

fn unit() -> Expression {
    expr(ExpressionKind::Literal(Literal::Unit))
}

fn intrinsic(which: JsIntrinsic, arguments: Vec<Expression>) -> Expression {
    expr(ExpressionKind::Call {
        function: which.name().to_string(),
        arguments,
    })
}

fn invoke(callee: Expression, arguments: Vec<Expression>) -> Expression {
    expr(ExpressionKind::Invoke {
        callee: Box::new(callee),
        arguments: arguments.into_iter().map(Argument::Positional).collect(),
    })
}

fn field(value: Expression, name: &str) -> Expression {
    expr(ExpressionKind::Field {
        value: Box::new(value),
        field: name.to_string(),
    })
}

fn binary(op: BinaryOp, left: Expression, right: Expression) -> Expression {
    expr(ExpressionKind::Binary {
        op,
        left: Box::new(left),
        right: Box::new(right),
    })
}

/// Lowers one parsed JavaScript module.
pub fn lower(ast: &JavaScriptAst) -> Result<Program, JavaScriptLowerError> {
    lower_module(&ast.module)
}

/// Lowers one JavaScript source string.
pub fn lower_source(source: &str) -> Result<Program, JavaScriptLowerError> {
    let ast = JavaScriptParser::parse(source).map_err(JavaScriptLowerError::new)?;
    lower(&ast)
}

/// Lowers one `swc_ecma_ast::Module` to the dynamic layer of
/// `uast-semantic`. TypeScript syntax nodes are accepted too: type
/// annotations and interfaces are erased, as they are at run time.
pub fn lower_module(module: &swc_ecma_ast::Module) -> Result<Program, JavaScriptLowerError> {
    Lowering::new().module(module)
}

/// Lowers a module to the static layer when every function it declares is
/// provable to compute with JavaScript numbers alone. Any other module —
/// objects, arrays, strings, host calls, classes, imports — is left to the
/// dynamic layer and `None` is returned.
pub fn lower_static(ast: &JavaScriptAst) -> Result<Option<Program>, JavaScriptLowerError> {
    static_forms::lower_static(ast)
}
