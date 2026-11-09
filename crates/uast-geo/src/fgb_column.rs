//! One attribute column of a FlatGeobuf file.

use serde::{Deserialize, Serialize};

/// A column the header declares: its name, type and whether it may be null.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FgbColumn {
    pub name: String,
    /// The column type code: 0 Byte, 1 UByte, 2 Bool, 3 Short, 4 UShort, 5 Int,
    /// 6 UInt, 7 Long, 8 ULong, 9 Float, 10 Double, 11 String, 12 Json,
    /// 13 DateTime, 14 Binary.
    pub column_type: u8,
    pub nullable: bool,
}

impl FgbColumn {
    /// The name of a column type code.
    pub const fn type_name(code: u8) -> &'static str {
        match code {
            0 => "Byte",
            1 => "UByte",
            2 => "Bool",
            3 => "Short",
            4 => "UShort",
            5 => "Int",
            6 => "UInt",
            7 => "Long",
            8 => "ULong",
            9 => "Float",
            10 => "Double",
            11 => "String",
            12 => "Json",
            13 => "DateTime",
            14 => "Binary",
            _ => "unknown",
        }
    }
}
