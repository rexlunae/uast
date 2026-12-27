use super::*;
use uast_semantic::{CallingConvention, CaptureKind, TypeDefinition, TypeId, ValueType};

impl Context<'_> {
    pub(super) fn add_type(&mut self, definition: TypeDefinition) -> TypeId {
        let id = TypeId(self.types.len() as u32);
        self.types.push(definition);
        id
    }

    pub(super) fn optional_type(&mut self, inner: ValueType) -> ValueType {
        if let Some(id) = self.types.iter().position(|definition| {
            matches!(definition, TypeDefinition::Optional { value } if *value == inner)
        }) {
            return ValueType::Aggregate(TypeId(id as u32));
        }
        ValueType::Aggregate(self.add_type(TypeDefinition::Optional { value: inner }))
    }

    pub(super) fn list_type(&mut self, element: ValueType) -> ValueType {
        if let Some(id) = self.types.iter().position(|definition| {
            matches!(definition, TypeDefinition::List { element: have } if *have == element)
        }) {
            return ValueType::Reference(TypeId(id as u32));
        }
        ValueType::Reference(self.add_type(TypeDefinition::List { element }))
    }

    pub(super) fn mapping_type(&mut self, key: ValueType, value: ValueType) -> ValueType {
        if let Some(id) = self.types.iter().position(|definition| {
            matches!(
                definition,
                TypeDefinition::Mapping { key: k, value: v, ordered: true }
                    if *k == key && *v == value
            )
        }) {
            return ValueType::Aggregate(TypeId(id as u32));
        }
        ValueType::Aggregate(self.add_type(TypeDefinition::Mapping {
            key,
            value,
            ordered: true,
        }))
    }

    pub(super) fn set_type(&mut self, element: ValueType) -> ValueType {
        if let Some(id) = self.types.iter().position(|definition| {
            matches!(
                definition,
                TypeDefinition::Set { element: have, ordered: true } if *have == element
            )
        }) {
            return ValueType::Aggregate(TypeId(id as u32));
        }
        ValueType::Aggregate(self.add_type(TypeDefinition::Set {
            element,
            ordered: true,
        }))
    }

    pub(super) fn function_type(
        &mut self,
        parameters: Vec<ValueType>,
        return_type: ValueType,
    ) -> ValueType {
        let definition = TypeDefinition::Function {
            parameters,
            return_type,
            capture: CaptureKind::None,
            calling_convention: CallingConvention::Default,
            variadic: false,
        };
        if let Some(id) = self.types.iter().position(|have| *have == definition) {
            return ValueType::Aggregate(TypeId(id as u32));
        }
        ValueType::Aggregate(self.add_type(definition))
    }

    pub(super) fn inner_definition(
        &self,
        ty: ValueType,
        pick: impl Fn(&TypeDefinition) -> Option<ValueType>,
    ) -> Option<ValueType> {
        let id = match ty {
            ValueType::Aggregate(id) | ValueType::Reference(id) => id,
            _ => return None,
        };
        self.types.get(id.0 as usize).and_then(pick)
    }

    pub(super) fn optional_inner(&self, ty: ValueType) -> Option<ValueType> {
        self.inner_definition(ty, |definition| match definition {
            TypeDefinition::Optional { value } => Some(*value),
            _ => None,
        })
    }

    pub(super) fn future_output(&self, ty: ValueType) -> Option<ValueType> {
        self.inner_definition(ty, |definition| match definition {
            TypeDefinition::Future { output } => Some(*output),
            _ => None,
        })
    }

    pub(super) fn mapping_parts(&self, ty: ValueType) -> Option<(ValueType, ValueType)> {
        let id = match ty {
            ValueType::Aggregate(id) | ValueType::Reference(id) => id,
            _ => return None,
        };
        match self.types.get(id.0 as usize) {
            Some(TypeDefinition::Mapping { key, value, .. }) => Some((*key, *value)),
            _ => None,
        }
    }

    pub(super) fn set_element(&self, ty: ValueType) -> Option<ValueType> {
        self.inner_definition(ty, |definition| match definition {
            TypeDefinition::Set { element, .. } => Some(*element),
            _ => None,
        })
    }

    pub(super) fn list_element(&self, ty: ValueType) -> Option<ValueType> {
        self.inner_definition(ty, |definition| match definition {
            TypeDefinition::List { element } => Some(*element),
            _ => None,
        })
    }

    pub(super) fn enum_parts(&self, ty: ValueType) -> Option<(String, EnumVariants)> {
        let id = match ty {
            ValueType::Aggregate(id) | ValueType::Reference(id) => id,
            _ => return None,
        };
        match self.types.get(id.0 as usize) {
            Some(TypeDefinition::Enum { name, variants, .. }) => Some((
                name.clone(),
                variants
                    .iter()
                    .map(|variant| {
                        (
                            variant.name.clone(),
                            variant
                                .fields
                                .iter()
                                .map(|field| (field.name.clone(), field.value_type))
                                .collect(),
                        )
                    })
                    .collect(),
            )),
            _ => None,
        }
    }
}
