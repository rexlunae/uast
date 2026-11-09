//! One field of a dBASE table.

use crate::DbfFieldType;
use serde::{Deserialize, Serialize};

/// A field descriptor: the column's name, type and width.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DbfField {
    /// The name, up to its first NUL, decoded in the table's encoding; `None`
    /// when its bytes cannot be read in it (or, with no known encoding, are not
    /// ASCII). The bytes stay in the tree either way.
    pub name: Option<String>,
    pub field_type: DbfFieldType,
    /// The width in bytes.
    pub length: u8,
    /// The digits after the decimal point, for numbers.
    pub decimals: u8,
    /// Where the field starts in a record, counting the deletion flag.
    pub offset: usize,
}
