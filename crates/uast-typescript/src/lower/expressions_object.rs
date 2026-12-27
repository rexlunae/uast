use super::*;
use swc_ecma_ast::{Expr, Lit};

impl Context<'_> {
    pub(super) fn lower_object(
        &mut self,
        object: &swc_ecma_ast::ObjectLit,
        expected: Option<ValueType>,
    ) -> R<Expression> {
        let Some(expected @ ValueType::Aggregate(_)) = expected else {
            return Err(self.unsupported(
                object.span,
                "object literal",
                "object literals lower only as discriminated union variants",
            ));
        };
        let Some((enum_name, variants)) = self.enum_parts(expected) else {
            return Err(self.unsupported(
                object.span,
                "object literal",
                "object literal expected a discriminated union",
            ));
        };
        let discriminant = self.discriminant(&enum_name).unwrap_or("kind").to_string();
        let mut entries: Vec<(String, &Expr)> = Vec::new();
        for property in &object.props {
            let swc_ecma_ast::PropOrSpread::Prop(property) = property else {
                return Err(self.unsupported(
                    object.span,
                    "object spread",
                    "object spread is not statically lowered",
                ));
            };
            let swc_ecma_ast::Prop::KeyValue(entry) = &**property else {
                return Err(self.unsupported(
                    object.span,
                    "object property",
                    "shorthand object properties are not statically lowered",
                ));
            };
            let key = match &entry.key {
                swc_ecma_ast::PropName::Ident(ident) => ident.sym.to_string(),
                swc_ecma_ast::PropName::Str(text) => text.value.to_string_lossy().into_owned(),
                _ => {
                    return Err(self.unsupported(
                        object.span,
                        "object key",
                        "computed object key is not statically lowered",
                    ));
                }
            };
            entries.push((key, &entry.value));
        }
        let tag = entries
            .iter()
            .find(|(key, _)| *key == discriminant)
            .and_then(|(_, value)| match value {
                Expr::Lit(Lit::Str(text)) => Some(text.value.to_string_lossy().into_owned()),
                _ => None,
            })
            .ok_or_else(|| {
                self.unsupported(
                    object.span,
                    "discriminated union",
                    "object literal has no string discriminant",
                )
            })?;
        let Some((_, fields)) = variants.iter().find(|(name, _)| *name == tag) else {
            return Err(self.unsupported(
                object.span,
                "discriminated union",
                format!("unknown union variant {tag:?}"),
            ));
        };
        let mut lowered = Vec::new();
        for (field_name, field_type) in fields {
            let Some((_, value)) = entries.iter().find(|(key, _)| key == field_name) else {
                return Err(self.unsupported(
                    object.span,
                    "discriminated union",
                    format!("variant {tag:?} is missing field {field_name:?}"),
                ));
            };
            lowered.push((
                field_name.clone(),
                self.lower_expression(value, Some(*field_type))?,
            ));
        }
        Ok(expr(ExpressionKind::Variant {
            value_type: expected,
            variant: tag,
            fields: lowered,
        }))
    }
}
