//! One attribute column of a FlatGeobuf file.

use crate::FgbColumnType;
use serde::{Deserialize, Serialize};

/// A column the header declares: its name, type and whether it may be null.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FgbColumn {
    pub name: String,
    /// The declared type, or `None` for a code the schema does not define.
    pub column_type: Option<FgbColumnType>,
    pub nullable: bool,
}
