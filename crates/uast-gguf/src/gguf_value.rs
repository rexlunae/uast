use std::fmt;

use serde::{Deserialize, Serialize};

/// One metadata value in a GGUF container.
///
/// A value is one of the scalar types the format declares, an array of them, or
/// a string. The two float types are stored as the bit patterns the file holds,
/// so the enum stays `Eq` and a value round-trips unchanged; [`Self::as_f32`]
/// and [`Self::as_f64`] read them back.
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
    Array(Vec<GgufValue>),
    Uint64(u64),
    Int64(i64),
    Float64(u64),
}

impl GgufValue {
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

    /// The elements of an array value, when this value is an array.
    pub fn elements(&self) -> Option<&[GgufValue]> {
        match self {
            Self::Array(values) => Some(values),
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
            Self::Float32(bits) => write!(f, "{}", f32::from_bits(*bits)),
            Self::Bool(value) => write!(f, "{value}"),
            Self::String(value) => f.write_str(value),
            // An array renders as its elements; a caller walking the tree sees
            // one token per element instead of this string.
            Self::Array(values) => {
                for (index, value) in values.iter().enumerate() {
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
