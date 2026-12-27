use super::*;
use swc_common::Spanned;
use swc_ecma_ast::{TsKeywordTypeKind as K, TsType, TsUnionOrIntersectionType as U};
use uast_semantic::TypeDefinition;

impl Context<'_> {
    /// The semantic type of a TypeScript type annotation.
    pub(super) fn resolve_type(&mut self, ts: &TsType) -> R<ValueType> {
        use TsType as T;
        match ts {
            T::TsKeywordType(keyword) => match keyword.kind {
                K::TsNumberKeyword => Ok(ValueType::Float),
                K::TsStringKeyword => Ok(ValueType::String),
                K::TsBooleanKeyword => Ok(ValueType::Boolean),
                K::TsVoidKeyword | K::TsUndefinedKeyword => Ok(ValueType::Unit),
                K::TsNeverKeyword => Ok(ValueType::Never),
                K::TsNullKeyword => Err(self.unsupported(
                    keyword.span,
                    "nullable type",
                    "null outside a union has no static type",
                )),
                _ => Err(self.unsupported(
                    keyword.span,
                    "type keyword",
                    "this type keyword is not statically lowered",
                )),
            },
            T::TsParenthesizedType(parenthesized) => self.resolve_type(&parenthesized.type_ann),
            T::TsArrayType(array) => {
                let element = self.resolve_type(&array.elem_type)?;
                Ok(self.list_type(element))
            }
            T::TsOptionalType(optional) => {
                let inner = self.resolve_type(&optional.type_ann)?;
                Ok(self.optional_type(inner))
            }
            T::TsTupleType(tuple) => {
                let mut elements = Vec::new();
                for element in &tuple.elem_types {
                    elements.push(self.resolve_type(&element.ty)?);
                }
                let id = self.add_type(TypeDefinition::Tuple { elements });
                Ok(ValueType::Aggregate(id))
            }
            T::TsTypeRef(reference) => self.resolve_type_ref(reference),
            T::TsUnionOrIntersectionType(U::TsUnionType(union)) => self.resolve_union(union),
            T::TsUnionOrIntersectionType(U::TsIntersectionType(intersection)) => Err(self
                .unsupported(
                    intersection.span,
                    "intersection type",
                    "intersection types are not statically lowered",
                )),
            T::TsConditionalType(conditional) => Err(self.unsupported(
                conditional.span,
                "conditional type",
                "conditional types are not statically lowered",
            )),
            T::TsMappedType(mapped) => Err(self.unsupported(
                mapped.span,
                "mapped type",
                "mapped types are not statically lowered",
            )),
            T::TsInferType(infer) => Err(self.unsupported(
                infer.span,
                "infer type",
                "infer types are not statically lowered",
            )),
            T::TsTypeOperator(operator) => self.resolve_type(&operator.type_ann),
            other => {
                Err(self.unsupported(other.span(), "type", "this type is not statically lowered"))
            }
        }
    }
}
