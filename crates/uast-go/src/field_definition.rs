use crate::GoType;

/// One field of a Go struct declaration.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FieldDefinition {
    pub name: String,
    pub value_type: GoType,
}
