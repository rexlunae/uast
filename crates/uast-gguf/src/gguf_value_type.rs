//! The value types a GGUF metadata entry declares.

use std::fmt;

use serde::{Deserialize, Serialize};

/// The declared type of one GGUF metadata value.
///
/// The container numbers its value types 0–12, and an entry's type cannot be
/// recovered from its value: `1` may be a `uint8`, an `int32`, a `float32` or a
/// one-character string, and every one of them renders as the same text. The
/// declared type is therefore a fact of its own, and it belongs in the type
/// system rather than in a `u32` beside the value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GgufValueType {
    Uint8,
    Int8,
    Uint16,
    Int16,
    Uint32,
    Int32,
    Float32,
    Bool,
    String,
    /// An array, whose element type the array itself declares.
    Array,
    Uint64,
    Int64,
    Float64,
}

impl GgufValueType {
    /// The type a value-type code names, when the code is one this reader knows.
    pub const fn from_code(code: u32) -> Option<Self> {
        Some(match code {
            0 => Self::Uint8,
            1 => Self::Int8,
            2 => Self::Uint16,
            3 => Self::Int16,
            4 => Self::Uint32,
            5 => Self::Int32,
            6 => Self::Float32,
            7 => Self::Bool,
            8 => Self::String,
            9 => Self::Array,
            10 => Self::Uint64,
            11 => Self::Int64,
            12 => Self::Float64,
            _ => return None,
        })
    }

    /// The value-type code this type serializes as.
    pub const fn code(self) -> u32 {
        match self {
            Self::Uint8 => 0,
            Self::Int8 => 1,
            Self::Uint16 => 2,
            Self::Int16 => 3,
            Self::Uint32 => 4,
            Self::Int32 => 5,
            Self::Float32 => 6,
            Self::Bool => 7,
            Self::String => 8,
            Self::Array => 9,
            Self::Uint64 => 10,
            Self::Int64 => 11,
            Self::Float64 => 12,
        }
    }

    /// The canonical name, which is also the attribute value the tree carries.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Uint8 => "uint8",
            Self::Int8 => "int8",
            Self::Uint16 => "uint16",
            Self::Int16 => "int16",
            Self::Uint32 => "uint32",
            Self::Int32 => "int32",
            Self::Float32 => "float32",
            Self::Bool => "bool",
            Self::String => "string",
            Self::Array => "array",
            Self::Uint64 => "uint64",
            Self::Int64 => "int64",
            Self::Float64 => "float64",
        }
    }

    /// The type a name names, the inverse of [`GgufValueType::name`].
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "uint8" => Self::Uint8,
            "int8" => Self::Int8,
            "uint16" => Self::Uint16,
            "int16" => Self::Int16,
            "uint32" => Self::Uint32,
            "int32" => Self::Int32,
            "float32" => Self::Float32,
            "bool" => Self::Bool,
            "string" => Self::String,
            "array" => Self::Array,
            "uint64" => Self::Uint64,
            "int64" => Self::Int64,
            "float64" => Self::Float64,
            _ => return None,
        })
    }

    /// Whether values of this type are numbers.
    ///
    /// A boolean and a string are not: `true` is not a number that happens to
    /// be spelled with letters, and `"27"` is not a number that happens to be
    /// spelled with digits.
    pub const fn is_numeric(self) -> bool {
        !matches!(self, Self::Bool | Self::String | Self::Array)
    }

    /// Every type, for tests and for a census of a container.
    pub const ALL: [Self; 13] = [
        Self::Uint8,
        Self::Int8,
        Self::Uint16,
        Self::Int16,
        Self::Uint32,
        Self::Int32,
        Self::Float32,
        Self::Bool,
        Self::String,
        Self::Array,
        Self::Uint64,
        Self::Int64,
        Self::Float64,
    ];
}

impl fmt::Display for GgufValueType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::GgufValueType;

    #[test]
    fn types_round_trip_through_their_codes_and_names() {
        for value_type in GgufValueType::ALL {
            assert_eq!(
                GgufValueType::from_code(value_type.code()),
                Some(value_type)
            );
            assert_eq!(
                GgufValueType::from_name(value_type.name()),
                Some(value_type)
            );
            assert_eq!(value_type.to_string(), value_type.name());
        }
    }

    #[test]
    fn the_codes_are_the_containers_and_unknown_codes_are_refused() {
        // The layout the format publishes: bool is 7, string 8, array 9.
        assert_eq!(GgufValueType::from_code(6), Some(GgufValueType::Float32));
        assert_eq!(GgufValueType::from_code(7), Some(GgufValueType::Bool));
        assert_eq!(GgufValueType::from_code(8), Some(GgufValueType::String));
        assert_eq!(GgufValueType::from_code(9), Some(GgufValueType::Array));
        assert_eq!(GgufValueType::from_code(12), Some(GgufValueType::Float64));
        assert_eq!(GgufValueType::from_code(13), None);
        assert_eq!(GgufValueType::from_name("float"), None);
    }

    #[test]
    fn only_the_number_types_are_numeric() {
        assert!(GgufValueType::Uint32.is_numeric());
        assert!(GgufValueType::Float64.is_numeric());
        assert!(!GgufValueType::Bool.is_numeric());
        assert!(!GgufValueType::String.is_numeric());
        assert!(!GgufValueType::Array.is_numeric());
    }
}
