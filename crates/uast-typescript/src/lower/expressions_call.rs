use super::*;
use swc_ecma_ast::{Callee, Expr, MemberProp};

impl Context<'_> {
    pub(super) fn lower_call(
        &mut self,
        call: &swc_ecma_ast::CallExpr,
        _expected: Option<ValueType>,
    ) -> R<Expression> {
        let Callee::Expr(callee) = &call.callee else {
            return Err(self.unsupported(
                call.span,
                "call",
                "super or dynamic import call is not statically lowered",
            ));
        };
        if let Expr::Ident(ident) = &**callee {
            let raw = ident.sym.to_string();
            let name = self.renames.get(&raw).cloned().unwrap_or(raw);
            let target = self.imports.get(&name).cloned().unwrap_or(name.clone());
            if let Some((parameters, _, _)) = self.signatures.get(&target) {
                let parameter_types = parameters.clone();
                let mut arguments = Vec::new();
                for (index, argument) in call.args.iter().enumerate() {
                    let expected = parameter_types.get(index).copied();
                    arguments.push(self.lower_expression(&argument.expr, expected)?);
                }
                return Ok(call_expr(&target, arguments));
            }
            if let Some(ty) = self.lookup(&name)
                && let Some(ValueType::Aggregate(id) | ValueType::Reference(id)) = Some(ty)
                && let Some(uast_semantic::TypeDefinition::Function { parameters, .. }) =
                    self.types.get(id.0 as usize).cloned()
            {
                let mut arguments = Vec::new();
                for (index, argument) in call.args.iter().enumerate() {
                    let expected = parameters.get(index).copied();
                    arguments.push(self.lower_expression(&argument.expr, expected)?);
                }
                return Ok(expr(ExpressionKind::CallValue {
                    callee: Box::new(Expression::new(
                        ExpressionKind::Name(name.clone()),
                        uast_core::Span::EMPTY,
                    )),
                    arguments,
                }));
            }
            if self.imports.contains_key(&name) {
                let mut arguments = Vec::new();
                for argument in &call.args {
                    arguments.push(self.lower_expression(&argument.expr, None)?);
                }
                return Ok(call_expr(&target, arguments));
            }
            return Err(self.unsupported(call.span, "call", format!("unknown function {name:?}")));
        }
        let Expr::Member(member) = &**callee else {
            return Err(self.unsupported(
                call.span,
                "call",
                "this call target is not statically lowered",
            ));
        };
        let (Expr::Ident(object), MemberProp::Ident(method)) = (&*member.obj, &member.prop) else {
            return Err(self.unsupported(
                call.span,
                "method call",
                "this method call is not statically lowered",
            ));
        };
        let object_name = object.sym.to_string();
        let ty = self.lookup(&object_name).ok_or_else(|| {
            self.unsupported(call.span, "method call", "unknown receiver variable")
        })?;
        if let Some((key_type, value_type)) = self.mapping_parts(ty) {
            if method.sym.as_ref() == "get" {
                let key = self.lower_expression(&call.args[0].expr, Some(key_type))?;
                let result_type = self.optional_type(value_type);
                return Ok(expr(ExpressionKind::MapGet {
                    map: Box::new(name(&object_name)),
                    key: Box::new(key),
                    result_type,
                }));
            }
            if method.sym.as_ref() == "has" {
                let key = self.lower_expression(&call.args[0].expr, Some(key_type))?;
                return Ok(expr(ExpressionKind::MapContains {
                    container: Box::new(name(&object_name)),
                    key: Box::new(key),
                }));
            }
        }
        if let Some(element) = self.set_element(ty)
            && method.sym.as_ref() == "has"
        {
            let key = self.lower_expression(&call.args[0].expr, Some(element))?;
            return Ok(expr(ExpressionKind::MapContains {
                container: Box::new(name(&object_name)),
                key: Box::new(key),
            }));
        }
        Err(self.unsupported(
            call.span,
            "method call",
            "this method call is not statically lowered",
        ))
    }
}

fn call_expr(function: &str, arguments: Vec<Expression>) -> Expression {
    expr(ExpressionKind::Call {
        function: function.to_string(),
        arguments,
    })
}
