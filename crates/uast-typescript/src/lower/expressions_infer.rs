use super::*;
use swc_ecma_ast::{BinaryOp as B, Callee, Expr, Lit, MemberProp, TsType};

impl Context<'_> {
    pub(super) fn infer_expression_type(&mut self, expression: &Expr) -> R<Option<ValueType>> {
        match expression {
            Expr::Lit(Lit::Num(_)) => Ok(Some(ValueType::Float)),
            Expr::Lit(Lit::Str(_)) => Ok(Some(ValueType::String)),
            Expr::Lit(Lit::Bool(_)) => Ok(Some(ValueType::Boolean)),
            Expr::Lit(Lit::Null(_)) => Ok(None),
            Expr::Ident(ident) => Ok(self.lookup(ident.sym.as_ref())),
            Expr::Paren(paren) => self.infer_expression_type(&paren.expr),
            Expr::TsAs(cast) => self.infer_expression_type(&cast.expr),
            Expr::TsTypeAssertion(cast) => self.infer_expression_type(&cast.expr),
            Expr::TsConstAssertion(cast) => self.infer_expression_type(&cast.expr),
            Expr::TsSatisfies(cast) => self.infer_expression_type(&cast.expr),
            Expr::TsNonNull(non_null) => {
                let inner = self.infer_expression_type(&non_null.expr)?;
                Ok(inner.and_then(|ty| self.optional_inner(ty).or(Some(ty))))
            }
            Expr::Unary(unary) => Ok(Some(match unary.op {
                swc_ecma_ast::UnaryOp::Bang => ValueType::Boolean,
                _ => ValueType::Float,
            })),
            Expr::Bin(bin) => Ok(Some(match bin.op {
                B::EqEq
                | B::EqEqEq
                | B::NotEq
                | B::NotEqEq
                | B::Lt
                | B::LtEq
                | B::Gt
                | B::GtEq
                | B::LogicalAnd
                | B::LogicalOr => ValueType::Boolean,
                B::Add => {
                    let left = self.infer_expression_type(&bin.left)?;
                    let right = self.infer_expression_type(&bin.right)?;
                    if left == Some(ValueType::String) || right == Some(ValueType::String) {
                        ValueType::String
                    } else {
                        ValueType::Float
                    }
                }
                _ => ValueType::Float,
            })),
            Expr::Member(member) => self.infer_member_type(member),
            Expr::Array(array) => {
                let Some(Some(first)) = array.elems.first() else {
                    return Ok(None);
                };
                let Some(element) = self.infer_expression_type(&first.expr)? else {
                    return Ok(None);
                };
                Ok(Some(self.list_type(element)))
            }
            Expr::Call(call) => self.infer_call_type(call),
            Expr::New(new_expr) => {
                let Expr::Ident(ident) = &*new_expr.callee else {
                    return Ok(None);
                };
                let arguments: Vec<TsType> = new_expr
                    .type_args
                    .as_ref()
                    .map(|params| params.params.iter().map(|ty| (**ty).clone()).collect())
                    .unwrap_or_default();
                match ident.sym.as_ref() {
                    "Map" if arguments.len() == 2 => {
                        let key = self.resolve_type(&arguments[0])?;
                        let value = self.resolve_type(&arguments[1])?;
                        Ok(Some(self.mapping_type(key, value)))
                    }
                    "Set" if arguments.len() == 1 => {
                        let element = self.resolve_type(&arguments[0])?;
                        Ok(Some(self.set_type(element)))
                    }
                    _ => Ok(None),
                }
            }
            Expr::Arrow(arrow) => self.infer_arrow_type(arrow),
            Expr::Await(await_expr) => {
                let future = self.infer_expression_type(&await_expr.arg)?;
                Ok(future.and_then(|ty| self.future_output(ty)))
            }
            Expr::Cond(conditional) => match self.infer_expression_type(&conditional.cons)? {
                Some(ty) => Ok(Some(ty)),
                None => self.infer_expression_type(&conditional.alt),
            },
            _ => Ok(None),
        }
    }

    fn infer_member_type(&mut self, member: &swc_ecma_ast::MemberExpr) -> R<Option<ValueType>> {
        let MemberProp::Ident(field) = &member.prop else {
            return Ok(None);
        };
        let field_name = field.sym.to_string();
        if field_name == "length" || field_name == "size" {
            return Ok(Some(ValueType::Float));
        }
        if let Expr::Ident(object) = &*member.obj {
            let object_name = object.sym.to_string();
            if self
                .denatured
                .iter()
                .rev()
                .any(|bindings| bindings.get(&object_name).is_some())
            {
                return Ok(self.lookup(&field_name));
            }
        }
        Ok(None)
    }

    fn infer_call_type(&mut self, call: &swc_ecma_ast::CallExpr) -> R<Option<ValueType>> {
        let Callee::Expr(callee) = &call.callee else {
            return Ok(None);
        };
        match &**callee {
            Expr::Ident(ident) => {
                let raw = ident.sym.to_string();
                let name = self.renames.get(&raw).cloned().unwrap_or(raw);
                let target = self
                    .imports
                    .get(&name)
                    .map_or_else(|| name.clone(), Clone::clone);
                if let Some((_, returns, _)) = self.signatures.get(&target) {
                    return Ok(Some(*returns));
                }
                if let Some(ty) = self.lookup(&name)
                    && let ValueType::Aggregate(id) | ValueType::Reference(id) = ty
                    && let Some(uast_semantic::TypeDefinition::Function { return_type, .. }) =
                        self.types.get(id.0 as usize)
                {
                    return Ok(Some(*return_type));
                }
                Ok(None)
            }
            Expr::Member(member) => {
                let (Expr::Ident(object), MemberProp::Ident(method)) = (&*member.obj, &member.prop)
                else {
                    return Ok(None);
                };
                let Some(ty) = self.lookup(object.sym.as_ref()) else {
                    return Ok(None);
                };
                if let Some((_, value)) = self.mapping_parts(ty) {
                    if method.sym.as_ref() == "get" {
                        return Ok(Some(self.optional_type(value)));
                    }
                    if method.sym.as_ref() == "has" {
                        return Ok(Some(ValueType::Boolean));
                    }
                }
                if self.set_element(ty).is_some() && method.sym.as_ref() == "has" {
                    return Ok(Some(ValueType::Boolean));
                }
                Ok(None)
            }
            _ => Ok(None),
        }
    }

    fn infer_arrow_type(&mut self, arrow: &swc_ecma_ast::ArrowExpr) -> R<Option<ValueType>> {
        let mut parameters = Vec::new();
        for parameter in &arrow.params {
            let swc_ecma_ast::Pat::Ident(identifier) = parameter else {
                return Ok(None);
            };
            let Some(annotation) = &identifier.type_ann else {
                return Ok(None);
            };
            parameters.push(self.resolve_type(&annotation.type_ann)?);
        }
        let return_type = match &arrow.return_type {
            Some(annotation) => self.resolve_type(&annotation.type_ann)?,
            None => match &*arrow.body {
                swc_ecma_ast::ArrowFunctionBody::Expr(expression) => {
                    match self.infer_expression_type(expression)? {
                        Some(ty) => ty,
                        None => return Ok(None),
                    }
                }
                swc_ecma_ast::ArrowFunctionBody::FunctionBody(_) => ValueType::Unit,
            },
        };
        Ok(Some(self.function_type(parameters, return_type)))
    }
}
