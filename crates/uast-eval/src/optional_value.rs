use crate::Value;

/// Runtime representation of a [`TypeDefinition::Optional`](uast_semantic::TypeDefinition::Optional) value.
#[derive(Clone)]
pub(crate) struct OptionalValue(pub(crate) Option<Value>);
