//! Annotation-driven TypeScript into the static layer of `uast-semantic`.
//!
//! Interfaces become `Interface`, discriminated unions `Enum` with `Match`,
//! generics `TypeParameter`, optional and nullable types `Optional`, and
//! `Array`/`Map`/`Set` their typed collections. A type-level construct with
//! no static form (a conditional or mapped type) is refused with its source
//! location so the caller may refuse it or fall back to the dynamic host.

mod aliases;
mod context;
mod context_types;
mod expressions;
mod expressions_call;
mod expressions_infer;
mod expressions_member;
mod expressions_new_arrow;
mod expressions_object;
mod functions;
mod resolve;
mod resolve_ref;
mod signatures;
mod statement_expr;
mod statement_if;
mod statements;
mod switch;
mod try_stmt;
mod types;
mod vars;

#[cfg(test)]
mod tests;

use crate::error::TypeScriptLowerError;
use crate::static_program::StaticProgram;
use crate::type_script_ast::TypeScriptAst;
use context::Context;
use swc_common::Spanned;
use uast_core::Span;
use uast_semantic::{
    BinaryOp, Declaration, Expression, ExpressionKind, Function, Literal, Parameter, ParameterKind,
    Signedness, Statement, ValueType,
};

type R<T> = Result<T, TypeScriptLowerError>;
type VariantFields = Vec<(String, ValueType)>;
type EnumVariants = Vec<(String, VariantFields)>;

/// The 32-bit integer the entry point returns.
const ENTRY_RETURN: ValueType = ValueType::Fixed {
    bits: 32,
    signedness: Signedness::Signed,
};

fn expr(kind: ExpressionKind) -> Expression {
    Expression::new(kind, Span::EMPTY)
}

fn name(text: &str) -> Expression {
    expr(ExpressionKind::Name(text.to_string()))
}

fn string(text: &str) -> Expression {
    expr(ExpressionKind::Literal(Literal::String(text.to_string())))
}

fn float(value: f64) -> Expression {
    expr(ExpressionKind::Literal(Literal::Float(format!(
        "{value:?}"
    ))))
}

fn call(function: &str, arguments: Vec<Expression>) -> Expression {
    expr(ExpressionKind::Call {
        function: function.to_string(),
        arguments,
    })
}

fn binary(op: BinaryOp, left: Expression, right: Expression) -> Expression {
    expr(ExpressionKind::Binary {
        op,
        left: Box::new(left),
        right: Box::new(right),
    })
}

/// Lowers an annotated TypeScript module to the static layer.
pub fn lower_static(
    ast: &TypeScriptAst,
    source: &str,
) -> Result<StaticProgram, TypeScriptLowerError> {
    let module = &ast.module;
    let mut ctx = Context::new(source);
    ctx.collect_module(module)?;
    let mut exported = std::collections::HashSet::new();
    let mut entry_statements = Vec::new();
    let mut saw_main = false;
    for item in &module.body {
        match item {
            swc_ecma_ast::ModuleItem::ModuleDecl(declaration) => {
                use swc_ecma_ast::ModuleDecl;
                if let ModuleDecl::ExportDecl(export) = declaration {
                    match &export.decl {
                        swc_ecma_ast::Decl::Fn(function) => {
                            let function_name = function.ident.sym.to_string();
                            ctx.lower_function(function)?;
                            if function_name != "main" {
                                exported.insert(function_name.clone());
                            } else {
                                saw_main = true;
                            }
                        }
                        swc_ecma_ast::Decl::TsInterface(_) | swc_ecma_ast::Decl::TsTypeAlias(_) => {
                        }
                        other => {
                            return Err(ctx.unsupported(
                                other.span(),
                                "export declaration",
                                "this exported declaration is not statically lowered",
                            ));
                        }
                    }
                }
            }
            swc_ecma_ast::ModuleItem::Stmt(statement) => match statement {
                swc_ecma_ast::Stmt::Decl(swc_ecma_ast::Decl::Fn(function)) => {
                    let function_name = function.ident.sym.to_string();
                    ctx.lower_function(function)?;
                    if function_name == "main" {
                        saw_main = true;
                    }
                }
                swc_ecma_ast::Stmt::Empty(_) => {}
                other => entry_statements.push(other.clone()),
            },
        }
    }
    let mut entry = None;
    if saw_main || !entry_statements.is_empty() {
        ctx.scopes.push(Default::default());
        let mut body = Vec::new();
        ctx.lower_statements(&entry_statements, &mut body)?;
        ctx.scopes.pop();
        if saw_main {
            body.push(Statement::Evaluate {
                value: call("__uast_main", vec![]),
            });
        }
        body.push(Statement::Return {
            value: expr(ExpressionKind::Literal(Literal::Fixed {
                value: "0".into(),
                bits: 32,
                signedness: Signedness::Signed,
            })),
        });
        let entry_name = "__uast_entry".to_string();
        ctx.functions.push(Function {
            name: entry_name.clone(),
            parameters: Vec::new(),
            return_type: ENTRY_RETURN,
            body,
            span: Span::EMPTY,
        });
        entry = Some(entry_name);
    }
    let program = uast_semantic::Program {
        functions: ctx.functions,
        declarations: Vec::<Declaration>::new(),
        types: ctx.types,
        function_meta: ctx.function_metas,
        ..uast_semantic::Program::default()
    };
    Ok(StaticProgram {
        program,
        entry,
        exported,
    })
}

#[allow(dead_code)]
fn parameter(name: &str, value_type: ValueType) -> Parameter {
    Parameter::new(name, value_type, Span::EMPTY)
}

#[allow(dead_code)]
fn constant(name: &str, value: f64) -> (String, Expression) {
    (name.to_string(), float(value))
}

#[allow(dead_code)]
fn _keep_parameter_kind() -> ParameterKind {
    ParameterKind::Positional
}
