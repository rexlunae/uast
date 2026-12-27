use crate::{ConstantValue, GoType};

/// A package-level Go constant: its type and its value.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ConstantInfo {
    pub value_type: GoType,
    pub value: ConstantValue,
}
