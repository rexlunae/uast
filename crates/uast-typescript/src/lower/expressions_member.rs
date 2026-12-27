use super::*;
use swc_ecma_ast::{Expr, MemberProp};

fn count_type() -> ValueType {
    ValueType::Fixed {
        bits: 64,
        signedness: Signedness::Signed,
    }
}

impl Context<'_> {
    pub(super) fn lower_member(&mut self, member: &swc_ecma_ast::MemberExpr) -> R<Expression> {
        let MemberProp::Ident(field) = &member.prop else {
            return Err(self.unsupported(
                member.span,
                "computed member",
                "computed member access is not statically lowered",
            ));
        };
        let field_name = field.sym.to_string();
        if let Expr::Ident(object) = &*member.obj {
            let object_name = object.sym.to_string();
            if let Some(fields) = self
                .denatured
                .iter()
                .rev()
                .find_map(|bindings| bindings.get(&object_name))
                && fields.iter().any(|(name, _)| *name == field_name)
            {
                return Ok(name(&field_name));
            }
            if field_name == "length"
                && let Some(ty) = self.lookup(&object_name)
            {
                let counted = if self.list_element(ty).is_some() {
                    Some(expr(ExpressionKind::Length {
                        value: Box::new(name(&object_name)),
                        value_type: count_type(),
                    }))
                } else if ty == ValueType::String {
                    Some(expr(ExpressionKind::ContainerLen {
                        container: Box::new(name(&object_name)),
                        value_type: count_type(),
                    }))
                } else {
                    None
                };
                if let Some(counted) = counted {
                    return Ok(expr(ExpressionKind::Convert {
                        to: ValueType::Float,
                        value: Box::new(counted),
                    }));
                }
            }
            if field_name == "size"
                && let Some(ty) = self.lookup(&object_name)
                && (self.mapping_parts(ty).is_some() || self.set_element(ty).is_some())
            {
                let counted = expr(ExpressionKind::ContainerLen {
                    container: Box::new(name(&object_name)),
                    value_type: count_type(),
                });
                return Ok(expr(ExpressionKind::Convert {
                    to: ValueType::Float,
                    value: Box::new(counted),
                }));
            }
        }
        let value = self.lower_expression(&member.obj, None)?;
        Ok(expr(ExpressionKind::Field {
            value: Box::new(value),
            field: field_name,
        }))
    }

    pub(super) fn lower_array(
        &mut self,
        array: &swc_ecma_ast::ArrayLit,
        expected: Option<ValueType>,
    ) -> R<Expression> {
        let (value_type, element_type) = match expected {
            Some(ty) if self.list_element(ty).is_some() => (ty, self.list_element(ty).unwrap()),
            _ => {
                let Some(Some(first)) = array.elems.first() else {
                    return Err(self.unsupported(
                        array.span,
                        "array literal",
                        "empty array literal needs an annotated element type",
                    ));
                };
                let element = self.infer_expression_type(&first.expr)?.ok_or_else(|| {
                    self.unsupported(
                        array.span,
                        "array literal",
                        "array element type is not known locally",
                    )
                })?;
                (self.list_type(element), element)
            }
        };
        let mut elements = Vec::new();
        for element in array.elems.iter().flatten() {
            elements.push(self.lower_expression(&element.expr, Some(element_type))?);
        }
        Ok(expr(ExpressionKind::Sequence {
            value_type,
            elements,
        }))
    }
}
