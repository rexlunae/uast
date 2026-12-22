use crate::Field;
use serde::{Deserialize, Serialize};

/// One variant of a tagged union / algebraic sum type
/// ([`TypeDefinition::Enum`](crate::TypeDefinition::Enum)).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Variant {
    pub name: String,
    #[serde(default)]
    pub fields: Vec<Field>,
    /// Optional explicit integer discriminant value.
    #[serde(default)]
    pub discriminant: Option<i128>,
}
