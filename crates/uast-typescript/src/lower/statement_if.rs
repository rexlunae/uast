use super::*;
use swc_ecma_ast::{BinaryOp, Expr, Lit, Stmt};
use uast_semantic::{MatchArm, Pattern};

impl Context<'_> {
    pub(super) fn lower_if(&mut self, statement: &Stmt, out: &mut Vec<Statement>) -> R<()> {
        let Stmt::If(branch) = statement else {
            unreachable!()
        };
        if let Expr::Bin(bin) = &*branch.test
            && let Some((variable, negated)) = self.null_comparison(bin)
            && let Some(value_type) = self.lookup(&variable)
            && let Some(inner) = self.optional_inner(value_type)
        {
            let then_body = self.lower_branch(&branch.cons, &variable, inner, negated)?;
            let else_body = match &branch.alt {
                Some(alternative) => self.lower_branch(alternative, &variable, inner, !negated)?,
                None => Vec::new(),
            };
            let (some_arm, none_arm) = if negated {
                (then_body, else_body)
            } else {
                (else_body, then_body)
            };
            out.push(Statement::Match {
                scrutinee: name(&variable),
                arms: vec![
                    MatchArm {
                        pattern: Pattern::Some(Box::new(Pattern::Binding(variable.clone()))),
                        guard: None,
                        body: some_arm,
                    },
                    MatchArm {
                        pattern: Pattern::None,
                        guard: None,
                        body: none_arm,
                    },
                ],
            });
            return Ok(());
        }
        let condition = self.lower_expression(&branch.test, Some(ValueType::Boolean))?;
        let then_body = self.named_branch(&branch.cons)?;
        let else_body = match &branch.alt {
            Some(alternative) => self.named_branch(alternative)?,
            None => Vec::new(),
        };
        out.push(Statement::If {
            condition,
            then_body,
            else_body,
        });
        Ok(())
    }

    pub(super) fn lower_return(&mut self, statement: &Stmt, out: &mut Vec<Statement>) -> R<()> {
        let Stmt::Return(ret) = statement else {
            unreachable!()
        };
        let expected = self.current_return;
        let value = match &ret.arg {
            None => {
                if expected == ValueType::Unit {
                    expr(ExpressionKind::Literal(Literal::Unit))
                } else {
                    return Err(self.unsupported(
                        ret.span,
                        "return",
                        "a bare return in a function that returns a value",
                    ));
                }
            }
            Some(argument) => {
                if let Some(inner) = self.optional_inner(expected) {
                    let is_null = matches!(&**argument, Expr::Lit(Lit::Null(_)))
                        || matches!(&**argument, Expr::Ident(ident) if ident.sym.as_ref() == "undefined");
                    if is_null {
                        expr(ExpressionKind::None {
                            value_type: expected,
                        })
                    } else {
                        expr(ExpressionKind::Some {
                            value_type: expected,
                            value: Box::new(self.lower_expression(argument, Some(inner))?),
                        })
                    }
                } else {
                    self.lower_expression(argument, Some(expected))?
                }
            }
        };
        out.push(Statement::Return { value });
        Ok(())
    }

    /// The variable and whether the comparison is `!== null` / `!= null`.
    fn null_comparison(&self, bin: &swc_ecma_ast::BinExpr) -> Option<(String, bool)> {
        let negated = match bin.op {
            BinaryOp::NotEqEq | BinaryOp::NotEq => true,
            BinaryOp::EqEqEq | BinaryOp::EqEq => false,
            _ => return None,
        };
        let is_null = |expr: &Expr| matches!(expr, Expr::Lit(Lit::Null(_)));
        match (&*bin.left, &*bin.right) {
            (Expr::Ident(ident), expr) if is_null(expr) => Some((ident.sym.to_string(), negated)),
            (expr, Expr::Ident(ident)) if is_null(expr) => Some((ident.sym.to_string(), negated)),
            _ => None,
        }
    }

    fn lower_branch(
        &mut self,
        statement: &Stmt,
        variable: &str,
        inner: ValueType,
        binds: bool,
    ) -> R<Vec<Statement>> {
        let mut body = Vec::new();
        self.push_scope();
        if binds {
            self.declare(variable, inner);
        }
        self.lower_statement(statement, &mut body)?;
        self.pop_scope();
        Ok(body)
    }

    fn named_branch(&mut self, statement: &Stmt) -> R<Vec<Statement>> {
        let mut body = Vec::new();
        self.push_scope();
        self.lower_statement(statement, &mut body)?;
        self.pop_scope();
        Ok(body)
    }
}
