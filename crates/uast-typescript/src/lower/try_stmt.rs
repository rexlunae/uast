use super::*;
use swc_ecma_ast::{Callee, Expr, Lit, Stmt};
use uast_semantic::TypedHandler;

impl Context<'_> {
    pub(super) fn lower_try(&mut self, statement: &Stmt, out: &mut Vec<Statement>) -> R<()> {
        let Stmt::Try(try_stmt) = statement else {
            unreachable!()
        };
        let exception_type = self.block_exception_type(&try_stmt.block.stmts)?;
        let mut body = Vec::new();
        self.push_scope();
        self.lower_statements(&try_stmt.block.stmts, &mut body)?;
        self.pop_scope();
        let mut handlers = Vec::new();
        if let Some(handler) = &try_stmt.handler {
            let name = match &handler.param {
                Some(swc_ecma_ast::Pat::Ident(identifier)) => Some(identifier.id.sym.to_string()),
                Some(_) => {
                    return Err(self.unsupported(
                        handler.span,
                        "catch parameter",
                        "destructured catch parameter is not statically lowered",
                    ));
                }
                None => None,
            };
            let mut handler_body = Vec::new();
            self.push_scope();
            if let (Some(name), Some(ty)) = (&name, exception_type) {
                self.declare(name, ty);
            }
            let result = self.lower_statements(&handler.body.stmts, &mut handler_body);
            self.pop_scope();
            result?;
            handlers.push(TypedHandler {
                exception_type,
                name,
                body: handler_body,
            });
        }
        let mut finally_body = Vec::new();
        if let Some(finalizer) = &try_stmt.finalizer {
            self.push_scope();
            let result = self.lower_statements(&finalizer.stmts, &mut finally_body);
            self.pop_scope();
            result?;
        }
        out.push(Statement::TypedTry {
            body,
            handlers,
            finally_body,
        });
        Ok(())
    }

    fn block_exception_type(&self, statements: &[Stmt]) -> R<Option<ValueType>> {
        for statement in statements {
            match statement {
                Stmt::Throw(throw) => {
                    return match &*throw.arg {
                        Expr::Lit(Lit::Str(_)) => Ok(Some(ValueType::String)),
                        Expr::Lit(Lit::Num(_)) => Ok(Some(ValueType::Float)),
                        Expr::Lit(Lit::Bool(_)) => Ok(Some(ValueType::Boolean)),
                        _ => Err(self.unsupported(
                            throw.span,
                            "exception type",
                            "thrown value has no static type",
                        )),
                    };
                }
                Stmt::Expr(expression) => {
                    if let Expr::Call(call) = &*expression.expr
                        && let Callee::Expr(callee) = &call.callee
                        && let Expr::Ident(ident) = &**callee
                        && let Some((_, _, Some(throws))) = self.signatures.get(ident.sym.as_ref())
                    {
                        return Ok(Some(*throws));
                    }
                }
                Stmt::If(branch) => {
                    if let Some(found) =
                        self.block_exception_type(std::slice::from_ref(&branch.cons))?
                    {
                        return Ok(Some(found));
                    }
                    if let Some(alternative) = &branch.alt
                        && let Some(found) =
                            self.block_exception_type(std::slice::from_ref(alternative))?
                    {
                        return Ok(Some(found));
                    }
                }
                Stmt::Block(block) => {
                    if let Some(found) = self.block_exception_type(&block.stmts)? {
                        return Ok(Some(found));
                    }
                }
                _ => {}
            }
        }
        Ok(None)
    }
}
