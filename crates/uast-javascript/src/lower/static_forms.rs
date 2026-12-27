use super::*;
use std::collections::HashMap;
use uast_semantic::{Function, Parameter, Program, Statement, ValueType};

/// Lowers a module to the static layer when every function it declares is
/// provable to compute with JavaScript numbers alone.
pub(super) fn lower_static(ast: &JavaScriptAst) -> R<Option<Program>> {
    let mut functions = Vec::new();
    for item in &ast.module.body {
        let swc_ecma_ast::ModuleItem::Stmt(swc_ecma_ast::Stmt::Decl(swc_ecma_ast::Decl::Fn(
            declaration,
        ))) = item
        else {
            return Ok(None);
        };
        let Some(body) = &declaration.function.body else {
            return Ok(None);
        };
        let mut params = Vec::new();
        let mut types = HashMap::new();
        for parameter in &declaration.function.params {
            let swc_ecma_ast::Pat::Ident(identifier) = &parameter.pat else {
                return Ok(None);
            };
            let local = identifier.id.sym.to_string();
            types.insert(local.clone(), ValueType::Float);
            params.push(Parameter::new(local, ValueType::Float, Span::EMPTY));
        }
        let Some(statement) = numeric_body(body, &types) else {
            return Ok(None);
        };
        functions.push(Function {
            name: declaration.ident.sym.to_string(),
            parameters: params,
            return_type: ValueType::Float,
            body: vec![Statement::Return { value: statement }],
            span: Span::EMPTY,
        });
    }
    if functions.is_empty() {
        return Ok(None);
    }
    Ok(Some(Program {
        functions,
        ..Program::default()
    }))
}

fn numeric_body(
    body: &swc_ecma_ast::FunctionBody,
    types: &HashMap<String, ValueType>,
) -> Option<Expression> {
    let [statement] = body.stmts.as_slice() else {
        return None;
    };
    let swc_ecma_ast::Stmt::Return(ret) = statement else {
        return None;
    };
    numeric_expression(ret.arg.as_deref()?, types)
}

fn numeric_expression(
    expression: &swc_ecma_ast::Expr,
    types: &HashMap<String, ValueType>,
) -> Option<Expression> {
    use swc_ecma_ast::Expr;
    match expression {
        Expr::Lit(swc_ecma_ast::Lit::Num(value)) => Some(number(value.value)),
        Expr::Ident(ident) => types
            .contains_key(ident.sym.as_ref())
            .then(|| name(ident.sym.as_ref())),
        Expr::Paren(paren) => numeric_expression(&paren.expr, types),
        Expr::Unary(unary) if unary.op == swc_ecma_ast::UnaryOp::Minus => {
            let operand = numeric_expression(&unary.arg, types)?;
            Some(expr(ExpressionKind::Unary {
                op: UnaryOp::Negate,
                operand: Box::new(operand),
            }))
        }
        Expr::Bin(bin) => {
            let op = match bin.op {
                swc_ecma_ast::BinaryOp::Add => BinaryOp::Add,
                swc_ecma_ast::BinaryOp::Sub => BinaryOp::Subtract,
                swc_ecma_ast::BinaryOp::Mul => BinaryOp::Multiply,
                swc_ecma_ast::BinaryOp::Div => BinaryOp::Divide,
                swc_ecma_ast::BinaryOp::Mod => BinaryOp::Remainder,
                _ => return None,
            };
            let left = numeric_expression(&bin.left, types)?;
            let right = numeric_expression(&bin.right, types)?;
            Some(binary(op, left, right))
        }
        _ => None,
    }
}
