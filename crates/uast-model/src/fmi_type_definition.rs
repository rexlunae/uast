//! A type a model description defines.

use serde::{Deserialize, Serialize};

use crate::FmiType;

/// A type a model description defines for its variables to declare: an FMI
/// 2.0 `SimpleType` or an FMI 3.0 `Float64Type`, `Int32Type` and so on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FmiTypeDefinition {
    /// Byte offset of the defining element.
    pub offset: u64,
    pub name: String,
    /// The variable type it refines.
    pub variable_type: FmiType,
    /// The unit a variable of this type has unless it states its own.
    pub unit: Option<String>,
}
