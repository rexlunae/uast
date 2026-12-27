use super::*;
use swc_ecma_ast::{TsLit, TsType, TsTypeElement, TsUnionOrIntersectionType};
use uast_semantic::{Field, TypeDefinition, Variant};

impl Context<'_> {
    pub(super) fn collect_alias(&mut self, alias: &swc_ecma_ast::TsTypeAliasDecl) -> R<()> {
        let name = alias.id.sym.to_string();
        if alias.type_params.is_some() {
            return Err(self.unsupported(
                alias.span,
                "generic type alias",
                "generic type aliases are not statically lowered",
            ));
        }
        if let Some((discriminant, variants)) = self.discriminated_union(&alias.type_ann)? {
            let variant_defs = variants
                .into_iter()
                .map(|(variant, fields)| Variant {
                    name: variant,
                    fields: fields
                        .into_iter()
                        .map(|(name, value_type)| Field { name, value_type })
                        .collect(),
                    discriminant: None,
                })
                .collect();
            let id = self.add_type(TypeDefinition::Enum {
                name: name.clone(),
                variants: variant_defs,
                discriminant: None,
                span: Span::EMPTY,
            });
            self.aliases.insert(name.clone(), ValueType::Aggregate(id));
            self.discriminants.insert(name, discriminant);
            return Ok(());
        }
        let ty = self.resolve_type(&alias.type_ann)?;
        self.aliases.insert(name, ty);
        Ok(())
    }

    /// When `ts` is a union of object types each discriminated by one
    /// string-literal property, its discriminator name and variants.
    fn discriminated_union(&mut self, ts: &TsType) -> R<Option<(String, EnumVariants)>> {
        let TsType::TsUnionOrIntersectionType(TsUnionOrIntersectionType::TsUnionType(union)) = ts
        else {
            return Ok(None);
        };
        let mut discriminant = None;
        let mut variants = Vec::new();
        for member in &union.types {
            let TsType::TsTypeLit(literal) = &**member else {
                return Ok(None);
            };
            let mut variant = None;
            let mut fields = Vec::new();
            for element in &literal.members {
                let TsTypeElement::TsPropertySignature(property) = element else {
                    return Ok(None);
                };
                let field_name = match &*property.key {
                    swc_ecma_ast::Expr::Ident(ident) => ident.sym.to_string(),
                    swc_ecma_ast::Expr::Lit(swc_ecma_ast::Lit::Str(text)) => {
                        text.value.to_string_lossy().into_owned()
                    }
                    _ => return Ok(None),
                };
                let Some(annotation) = &property.type_ann else {
                    return Ok(None);
                };
                if let TsType::TsLitType(literal) = &*annotation.type_ann
                    && let TsLit::Str(text) = &literal.lit
                {
                    match &discriminant {
                        Some(existing) if *existing != field_name => return Ok(None),
                        Some(_) => {}
                        None => discriminant = Some(field_name.clone()),
                    }
                    variant = Some(text.value.to_string_lossy().into_owned());
                    continue;
                }
                let ty = self.resolve_type(&annotation.type_ann)?;
                fields.push((field_name, ty));
            }
            match variant {
                Some(variant) => variants.push((variant, fields)),
                None => return Ok(None),
            }
        }
        let Some(discriminant) = discriminant else {
            return Ok(None);
        };
        Ok(Some((discriminant, variants)))
    }
}
