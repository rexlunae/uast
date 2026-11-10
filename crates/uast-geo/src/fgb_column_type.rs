//! The type of a FlatGeobuf attribute column.

use serde::{Deserialize, Serialize};

/// The column types a FlatGeobuf header can declare.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FgbColumnType {
    Byte,
    UByte,
    Bool,
    Short,
    UShort,
    Int,
    UInt,
    Long,
    ULong,
    Float,
    Double,
    String,
    Json,
    DateTime,
    Binary,
}

impl FgbColumnType {
    /// The type a code names.
    pub const fn of_code(code: u8) -> Option<Self> {
        Some(match code {
            0 => Self::Byte,
            1 => Self::UByte,
            2 => Self::Bool,
            3 => Self::Short,
            4 => Self::UShort,
            5 => Self::Int,
            6 => Self::UInt,
            7 => Self::Long,
            8 => Self::ULong,
            9 => Self::Float,
            10 => Self::Double,
            11 => Self::String,
            12 => Self::Json,
            13 => Self::DateTime,
            14 => Self::Binary,
            _ => return None,
        })
    }

    /// The type's name in the FlatGeobuf schema.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Byte => "Byte",
            Self::UByte => "UByte",
            Self::Bool => "Bool",
            Self::Short => "Short",
            Self::UShort => "UShort",
            Self::Int => "Int",
            Self::UInt => "UInt",
            Self::Long => "Long",
            Self::ULong => "ULong",
            Self::Float => "Float",
            Self::Double => "Double",
            Self::String => "String",
            Self::Json => "Json",
            Self::DateTime => "DateTime",
            Self::Binary => "Binary",
        }
    }
}
