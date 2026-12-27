use super::*;
use swc_common::Spanned;
use swc_ecma_ast::{BinaryOp as B, Expr, Lit, UnaryOp as U};

impl Context<'_> {
    pub(super) fn lower_expression(
        &mut self,
        expression: &Expr,
        expected: Option<ValueType>,
    ) -> R<Expression> {
        match expression {
            Expr::Lit(literal) => self.lower_literal(literal, expected),
            Expr::Ident(ident) => Ok(name(ident.sym.as_ref())),
            Expr::Paren(paren) => self.lower_expression(&paren.expr, expected),
            Expr::TsAs(cast) => self.lower_expression(&cast.expr, expected),
            Expr::TsTypeAssertion(cast) => self.lower_expression(&cast.expr, expected),
            Expr::TsConstAssertion(cast) => self.lower_expression(&cast.expr, expected),
            Expr::TsSatisfies(cast) => self.lower_expression(&cast.expr, expected),
            Expr::TsNonNull(non_null) => self.lower_expression(&non_null.expr, expected),
            Expr::Unary(unary) => match unary.op {
                U::Minus => Ok(expr(ExpressionKind::Unary {
                    op: uast_semantic::UnaryOp::Negate,
                    operand: Box::new(self.lower_expression(&unary.arg, Some(ValueType::Float))?),
                })),
                U::Bang => Ok(expr(ExpressionKind::Unary {
                    op: uast_semantic::UnaryOp::Not,
                    operand: Box::new(self.lower_expression(&unary.arg, Some(ValueType::Boolean))?),
                })),
                _ => Err(self.unsupported(
                    unary.span,
                    "unary operator",
                    "this unary operator is not statically lowered",
                )),
            },
            Expr::Bin(bin) => self.lower_binary(bin),
            Expr::Member(member) => self.lower_member(member),
            Expr::Array(array) => self.lower_array(array, expected),
            Expr::Object(object) => self.lower_object(object, expected),
            Expr::Cond(conditional) => {
                let condition =
                    self.lower_expression(&conditional.test, Some(ValueType::Boolean))?;
                let then_value = self.lower_expression(&conditional.cons, expected)?;
                let else_value = self.lower_expression(&conditional.alt, expected)?;
                Ok(expr(ExpressionKind::Conditional {
                    condition: Box::new(condition),
                    then_value: Box::new(then_value),
                    else_value: Box::new(else_value),
                }))
            }
            Expr::Call(call) => self.lower_call(call, expected),
            Expr::New(new_expr) => self.lower_new(new_expr),
            Expr::Arrow(arrow) => self.lower_arrow(arrow, expected),
            Expr::Await(await_expr) => {
                let future = self.lower_expression(&await_expr.arg, None)?;
                Ok(expr(ExpressionKind::Await {
                    future: Box::new(future),
                }))
            }
            other => Err(self.unsupported(
                other.span(),
                "expression",
                "this expression is not statically lowered",
            )),
        }
    }

    fn lower_literal(&self, literal: &Lit, expected: Option<ValueType>) -> R<Expression> {
        match literal {
            Lit::Num(number) => {
                if let Some(ValueType::Fixed { bits, signedness }) = expected {
                    let value = number.value as i64;
                    Ok(expr(ExpressionKind::Literal(Literal::Fixed {
                        value: value.to_string(),
                        bits,
                        signedness,
                    })))
                } else {
                    Ok(float(number.value))
                }
            }
            Lit::Str(text) => Ok(string(&text.value.to_string_lossy())),
            Lit::Bool(value) => Ok(expr(ExpressionKind::Literal(Literal::Boolean(value.value)))),
            Lit::Null(_) => match expected {
                Some(ty) => Ok(expr(ExpressionKind::None { value_type: ty })),
                None => Err(self.unsupported(
                    literal.span(),
                    "null",
                    "null needs an Optional expected type",
                )),
            },
            other => Err(self.unsupported(
                other.span(),
                "literal",
                "this literal is not statically lowered",
            )),
        }
    }

    fn lower_binary(&mut self, bin: &swc_ecma_ast::BinExpr) -> R<Expression> {
        let op = match bin.op {
            B::Add => BinaryOp::Add,
            B::Sub => BinaryOp::Subtract,
            B::Mul => BinaryOp::Multiply,
            B::Div => BinaryOp::Divide,
            B::Mod => BinaryOp::Remainder,
            B::EqEq | B::EqEqEq => BinaryOp::Equal,
            B::NotEq | B::NotEqEq => BinaryOp::NotEqual,
            B::Lt => BinaryOp::Less,
            B::LtEq => BinaryOp::LessEqual,
            B::Gt => BinaryOp::Greater,
            B::GtEq => BinaryOp::GreaterEqual,
            B::LogicalAnd => BinaryOp::And,
            B::LogicalOr => BinaryOp::Or,
            _ => {
                return Err(self.unsupported(
                    bin.span,
                    "binary operator",
                    "this operator is not statically lowered",
                ));
            }
        };
        let expected = if matches!(op, BinaryOp::And | BinaryOp::Or) {
            Some(ValueType::Boolean)
        } else {
            None
        };
        let left = self.lower_expression(&bin.left, expected)?;
        let right = self.lower_expression(&bin.right, expected)?;
        Ok(binary(op, left, right))
    }
}
