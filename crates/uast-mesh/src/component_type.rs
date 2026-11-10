//! The scalar type of an accessor's components.

use serde::{Deserialize, Serialize};

/// The scalar type of an accessor's components, glTF's `componentType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ComponentType {
    /// `5120`, a signed byte.
    Byte,
    /// `5121`, an unsigned byte.
    UnsignedByte,
    /// `5122`, a signed 16-bit integer.
    Short,
    /// `5123`, an unsigned 16-bit integer.
    UnsignedShort,
    /// `5125`, an unsigned 32-bit integer.
    UnsignedInt,
    /// `5126`, a 32-bit float.
    Float,
}

impl ComponentType {
    /// The type a `componentType` code names.
    pub fn from_code(code: u64) -> Option<Self> {
        Some(match code {
            5120 => Self::Byte,
            5121 => Self::UnsignedByte,
            5122 => Self::Short,
            5123 => Self::UnsignedShort,
            5125 => Self::UnsignedInt,
            5126 => Self::Float,
            _ => return None,
        })
    }

    /// The `componentType` code.
    pub const fn code(self) -> u64 {
        match self {
            Self::Byte => 5120,
            Self::UnsignedByte => 5121,
            Self::Short => 5122,
            Self::UnsignedShort => 5123,
            Self::UnsignedInt => 5125,
            Self::Float => 5126,
        }
    }

    /// Bytes per component.
    pub const fn size(self) -> u64 {
        match self {
            Self::Byte | Self::UnsignedByte => 1,
            Self::Short | Self::UnsignedShort => 2,
            Self::UnsignedInt | Self::Float => 4,
        }
    }

    /// The component at the start of `bytes`, little-endian as glTF stores
    /// it. `normalized` maps an integer onto `[0, 1]` or `[-1, 1]` (glTF 2.0
    /// §3.11).
    pub fn read(self, bytes: &[u8], normalized: bool) -> f64 {
        let raw = match self {
            Self::Byte => f64::from(bytes[0] as i8),
            Self::UnsignedByte => f64::from(bytes[0]),
            Self::Short => f64::from(i16::from_le_bytes([bytes[0], bytes[1]])),
            Self::UnsignedShort => f64::from(u16::from_le_bytes([bytes[0], bytes[1]])),
            Self::UnsignedInt => {
                f64::from(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
            }
            Self::Float => f64::from(f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])),
        };
        if !normalized {
            return raw;
        }
        match self {
            Self::Byte => (raw / 127.0).max(-1.0),
            Self::UnsignedByte => raw / 255.0,
            Self::Short => (raw / 32767.0).max(-1.0),
            Self::UnsignedShort => raw / 65535.0,
            Self::UnsignedInt | Self::Float => raw,
        }
    }
}
