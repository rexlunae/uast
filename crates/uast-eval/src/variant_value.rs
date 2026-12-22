use crate::Value;
use uast_semantic::ValueType;

/// Runtime representation of a [`TypeDefinition::Enum`](uast_semantic::TypeDefinition::Enum) value.
#[derive(Clone)]
pub(crate) struct VariantValue {
    pub(crate) value_type: ValueType,
    pub(crate) variant: String,
    pub(crate) fields: Vec<(String, Value)>,
}
