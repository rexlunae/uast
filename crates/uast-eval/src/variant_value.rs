use crate::Value;

/// Runtime representation of a [`TypeDefinition::Enum`](uast_semantic::TypeDefinition::Enum) value.
#[derive(Clone)]
pub(crate) struct VariantValue {
    pub(crate) variant: String,
    pub(crate) fields: Vec<(String, Value)>,
}
