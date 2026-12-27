use super::*;
use swc_common::Spanned;
use swc_ecma_ast::{Decl, Stmt};

impl Context<'_> {
    pub(super) fn lower_statements(
        &mut self,
        statements: &[Stmt],
        out: &mut Vec<Statement>,
    ) -> R<()> {
        for statement in statements {
            self.lower_statement(statement, out)?;
        }
        Ok(())
    }

    pub(super) fn lower_statement(&mut self, statement: &Stmt, out: &mut Vec<Statement>) -> R<()> {
        match statement {
            Stmt::Empty(_) => Ok(()),
            Stmt::Decl(Decl::Var(variable)) => self.lower_var(variable, out),
            Stmt::Decl(Decl::Fn(_)) => Ok(()),
            Stmt::Expr(expression) => self.lower_expression_statement(&expression.expr, out),
            Stmt::Block(block) => {
                self.push_scope();
                let result = self.lower_statements(&block.stmts, out);
                self.pop_scope();
                result
            }
            Stmt::Return(_) => self.lower_return(statement, out),
            Stmt::If(_) => self.lower_if(statement, out),
            Stmt::Switch(_) => self.lower_switch(statement, out),
            Stmt::Try(_) => self.lower_try(statement, out),
            Stmt::Throw(throw) => {
                let expected = self.current_throws;
                let value = self.lower_expression(&throw.arg, expected)?;
                out.push(Statement::TypedRaise { value });
                Ok(())
            }
            Stmt::While(loop_stmt) => {
                let condition = self.lower_expression(&loop_stmt.test, Some(ValueType::Boolean))?;
                let mut body = Vec::new();
                self.push_scope();
                self.lower_statement(&loop_stmt.body, &mut body)?;
                self.pop_scope();
                out.push(Statement::While {
                    condition,
                    body,
                    label: None,
                });
                Ok(())
            }
            Stmt::Break(_) => {
                out.push(Statement::Break { label: None });
                Ok(())
            }
            Stmt::Continue(_) => {
                out.push(Statement::Continue { label: None });
                Ok(())
            }
            other => Err(self.unsupported(
                other.span(),
                "statement",
                "this statement is not statically lowered",
            )),
        }
    }
}
