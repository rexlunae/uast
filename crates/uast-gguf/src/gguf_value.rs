use std::fmt;

use serde::{Deserialize, Serialize};

use crate::GgufValueType;

/// One metadata value in a GGUF container.
///
/// A value is one of the scalar types the format declares, an array of them, or
/// a string. The two float types are stored as the bit patterns the file holds,
/// so the enum stays `Eq` and a value round-trips unchanged; [`Self::as_f32`]
/// and [`Self::as_f64`] read them back.
///
/// The value carries its own type rather than repeating a declared code: the
/// reader parses a value *according to* the type the file declares, so the
/// variant is that claim, and [`Self::value_type`] is how it is asked for. An
/// array also keeps its element type, which the file declares once in the array
/// header and which no element of an empty array could supply.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum GgufValue {
    Uint8(u8),
    Int8(i8),
    Uint16(u16),
    Int16(i16),
    Uint32(u32),
    Int32(i32),
    Float32(u32),
    Bool(bool),
    String(String),
    Array {
        /// The type the array declares for its elements.
        element: GgufValueType,
        elements: Vec<GgufValue>,
    },
    Uint64(u64),
    Int64(i64),
    Float64(u64),
}

impl GgufValue {
    /// The type of this value, as the file declared it.
    pub const fn value_type(&self) -> GgufValueType {
        match self {
            Self::Uint8(_) => GgufValueType::Uint8,
            Self::Int8(_) => GgufValueType::Int8,
            Self::Uint16(_) => GgufValueType::Uint16,
            Self::Int16(_) => GgufValueType::Int16,
            Self::Uint32(_) => GgufValueType::Uint32,
            Self::Int32(_) => GgufValueType::Int32,
            Self::Float32(_) => GgufValueType::Float32,
            Self::Bool(_) => GgufValueType::Bool,
            Self::String(_) => GgufValueType::String,
            Self::Array { .. } => GgufValueType::Array,
            Self::Uint64(_) => GgufValueType::Uint64,
            Self::Int64(_) => GgufValueType::Int64,
            Self::Float64(_) => GgufValueType::Float64,
        }
    }

    /// The element type of an array value, when this value is an array.
    pub const fn element_type(&self) -> Option<GgufValueType> {
        match self {
            Self::Array { element, .. } => Some(*element),
            _ => None,
        }
    }

    /// The 32-bit float this value holds, when it holds one.
    pub fn as_f32(&self) -> Option<f32> {
        match self {
            Self::Float32(bits) => Some(f32::from_bits(*bits)),
            _ => None,
        }
    }

    /// The 64-bit float this value holds, when it holds one.
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Float64(bits) => Some(f64::from_bits(*bits)),
            _ => None,
        }
    }

    /// The value as an unsigned integer, when it holds an integer that fits.
    pub fn as_u64(&self) -> Option<u64> {
        match self {
            Self::Uint8(value) => Some(u64::from(*value)),
            Self::Uint16(value) => Some(u64::from(*value)),
            Self::Uint32(value) => Some(u64::from(*value)),
            Self::Uint64(value) => Some(*value),
            Self::Int8(value) => u64::try_from(*value).ok(),
            Self::Int16(value) => u64::try_from(*value).ok(),
            Self::Int32(value) => u64::try_from(*value).ok(),
            Self::Int64(value) => u64::try_from(*value).ok(),
            _ => None,
        }
    }

    /// The text this value holds, when it holds one.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(value) => Some(value),
            _ => None,
        }
    }

    /// The elements of an array value, when this value is an array.
    pub fn elements(&self) -> Option<&[GgufValue]> {
        match self {
            Self::Array { elements, .. } => Some(elements),
            _ => None,
        }
    }
}

impl fmt::Display for GgufValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Uint8(value) => write!(f, "{value}"),
            Self::Int8(value) => write!(f, "{value}"),
            Self::Uint16(value) => write!(f, "{value}"),
            Self::Int16(value) => write!(f, "{value}"),
            Self::Uint32(value) => write!(f, "{value}"),
            Self::Int32(value) => write!(f, "{value}"),
            // The shortest decimal that reads back as the same float, so the
            // text of a float is not a lossy rendering of it.
            Self::Float32(bits) => write!(f, "{}", f32::from_bits(*bits)),
            Self::Bool(value) => write!(f, "{value}"),
            Self::String(value) => f.write_str(value),
            // An array renders as its elements; a caller walking the tree sees
            // one token per element instead of this string.
            Self::Array { elements, .. } => {
                for (index, value) in elements.iter().enumerate() {
                    if index > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{value}")?;
                }
                Ok(())
            }
            Self::Uint64(value) => write!(f, "{value}"),
            Self::Int64(value) => write!(f, "{value}"),
            Self::Float64(bits) => write!(f, "{}", f64::from_bits(*bits)),
        }
    }
}
