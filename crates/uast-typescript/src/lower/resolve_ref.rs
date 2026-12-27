use super::*;
use swc_common::Spanned;
use swc_ecma_ast::{TsEntityName, TsKeywordTypeKind as K, TsType};
use uast_semantic::TypeDefinition;

impl Context<'_> {
    pub(super) fn resolve_type_ref(&mut self, reference: &swc_ecma_ast::TsTypeRef) -> R<ValueType> {
        let name = match &reference.type_name {
            TsEntityName::Ident(ident) => ident.sym.to_string(),
            TsEntityName::TsQualifiedName(qualified) => {
                return Err(self.unsupported(
                    qualified.span(),
                    "qualified type name",
                    "qualified type names are not statically lowered",
                ));
            }
        };
        let arguments: Vec<TsType> = reference
            .type_params
            .as_ref()
            .map(|params| params.params.iter().map(|ty| (**ty).clone()).collect())
            .unwrap_or_default();
        if let Some(index) = self.type_params.iter().position(|param| *param == name) {
            return Ok(ValueType::TypeParam(index as u16));
        }
        match name.as_str() {
            "Array" => {
                if let Some(element) = arguments.first() {
                    let element = self.resolve_type(element)?;
                    return Ok(self.list_type(element));
                }
            }
            "Map" if arguments.len() == 2 => {
                let key = self.resolve_type(&arguments[0])?;
                let value = self.resolve_type(&arguments[1])?;
                return Ok(self.mapping_type(key, value));
            }
            "Set" if arguments.len() == 1 => {
                let element = self.resolve_type(&arguments[0])?;
                return Ok(self.set_type(element));
            }
            "Promise" if arguments.len() == 1 => {
                let output = self.resolve_type(&arguments[0])?;
                let id = self.add_type(TypeDefinition::Future { output });
                return Ok(ValueType::Aggregate(id));
            }
            _ => {}
        }
        if let Some(alias) = self.aliases.get(&name).copied() {
            return Ok(alias);
        }
        Err(self.unsupported(
            reference.span,
            "type reference",
            format!("unknown type {name:?}"),
        ))
    }

    pub(super) fn resolve_union(&mut self, union: &swc_ecma_ast::TsUnionType) -> R<ValueType> {
        let is_null = |ty: &TsType| {
            matches!(
                ty,
                TsType::TsKeywordType(keyword)
                    if matches!(keyword.kind, K::TsNullKeyword | K::TsUndefinedKeyword)
            )
        };
        if union.types.len() == 2 && (is_null(&union.types[0]) || is_null(&union.types[1])) {
            let inner = if is_null(&union.types[0]) {
                self.resolve_type(&union.types[1])?
            } else {
                self.resolve_type(&union.types[0])?
            };
            return Ok(self.optional_type(inner));
        }
        Err(self.unsupported(
            union.span,
            "union type",
            "only discriminated unions and nullable types are statically lowered",
        ))
    }
}
