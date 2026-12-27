use crate::FieldDefinition;

/// A Go struct type declared at package scope.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct StructDefinition {
    pub name: String,
    pub fields: Vec<FieldDefinition>,
}
