use crate::{ConstantValue, GoType};

/// A package-level variable: its type and constant initial value, when one
/// is written as a literal constant.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct VariableInfo {
    pub value_type: GoType,
    pub initial: Option<ConstantValue>,
}
