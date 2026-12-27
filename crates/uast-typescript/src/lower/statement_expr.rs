use super::*;
use swc_ecma_ast::{AssignTarget, Callee, Expr, MemberProp, SimpleAssignTarget};
use uast_semantic::{Place, Projection};

impl Context<'_> {
    pub(super) fn lower_expression_statement(
        &mut self,
        expression: &Expr,
        out: &mut Vec<Statement>,
    ) -> R<()> {
        if self.is_console_log(expression) {
            let Expr::Call(call) = expression else {
                unreachable!()
            };
            let mut values = Vec::new();
            for argument in &call.args {
                values.push(self.lower_expression(&argument.expr, None)?);
            }
            out.push(Statement::Print { values });
            return Ok(());
        }
        if let Expr::Call(call) = expression
            && let Callee::Expr(callee) = &call.callee
            && let Expr::Member(member) = &**callee
            && let Expr::Ident(object) = &*member.obj
            && let MemberProp::Ident(method) = &member.prop
            && let Some(ty) = self.lookup(object.sym.as_ref())
        {
            let object_name = object.sym.to_string();
            if let Some((key_type, value_type)) = self.mapping_parts(ty)
                && method.sym.as_ref() == "set"
            {
                let key = self.lower_expression(&call.args[0].expr, Some(key_type))?;
                let value = self.lower_expression(&call.args[1].expr, Some(value_type))?;
                out.push(Statement::MapInsert {
                    map: name(&object_name),
                    key,
                    value,
                });
                return Ok(());
            }
            if let Some(element) = self.set_element(ty)
                && method.sym.as_ref() == "add"
            {
                let value = self.lower_expression(&call.args[0].expr, Some(element))?;
                out.push(Statement::SetInsert {
                    set: name(&object_name),
                    value,
                });
                return Ok(());
            }
            if let Some(element) = self.list_element(ty)
                && method.sym.as_ref() == "push"
            {
                let value = self.lower_expression(&call.args[0].expr, Some(element))?;
                out.push(Statement::Push {
                    list: name(&object_name),
                    value,
                });
                return Ok(());
            }
        }
        if let Expr::Assign(assignment) = expression
            && assignment.op == swc_ecma_ast::AssignOp::Assign
        {
            match &assignment.left {
                AssignTarget::Simple(SimpleAssignTarget::Ident(identifier)) => {
                    let expected = self.lookup(identifier.id.sym.as_ref());
                    let value = self.lower_expression(&assignment.right, expected)?;
                    out.push(Statement::Assign {
                        name: identifier.id.sym.to_string(),
                        value,
                        span: Span::EMPTY,
                    });
                    return Ok(());
                }
                AssignTarget::Simple(SimpleAssignTarget::Member(member)) => {
                    let Expr::Ident(object) = &*member.obj else {
                        return Err(self.unsupported(
                            member.span,
                            "assignment",
                            "assignment through an expression is not statically lowered",
                        ));
                    };
                    let path = match &member.prop {
                        MemberProp::Ident(field) => Projection::Field(field.sym.to_string()),
                        MemberProp::Computed(computed) => {
                            Projection::Index(self.lower_expression(&computed.expr, None)?)
                        }
                        MemberProp::PrivateName(_) => {
                            return Err(self.unsupported(
                                member.span,
                                "private name",
                                "private members are not statically lowered",
                            ));
                        }
                    };
                    let value = self.lower_expression(&assignment.right, None)?;
                    out.push(Statement::Set {
                        place: Place {
                            root: object.sym.to_string(),
                            path: vec![path],
                        },
                        value,
                        span: Span::EMPTY,
                    });
                    return Ok(());
                }
                _ => {}
            }
        }
        let value = self.lower_expression(expression, None)?;
        out.push(Statement::Evaluate { value });
        Ok(())
    }

    fn is_console_log(&self, expression: &Expr) -> bool {
        let Expr::Call(call) = expression else {
            return false;
        };
        let Callee::Expr(callee) = &call.callee else {
            return false;
        };
        let Expr::Member(member) = &**callee else {
            return false;
        };
        let Expr::Ident(console) = &*member.obj else {
            return false;
        };
        console.sym.as_ref() == "console"
            && matches!(&member.prop, MemberProp::Ident(method) if method.sym.as_ref() == "log")
    }
}
