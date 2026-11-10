//! The scalar types a PLY property may have.

use uast_core::ByteOrder;

/// A PLY scalar type, under either of its two spellings (`uchar` and `uint8`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PlyScalar {
    Int8,
    Uint8,
    Int16,
    Uint16,
    Int32,
    Uint32,
    Float32,
    Float64,
}

impl PlyScalar {
    pub(crate) fn from_name(name: &[u8]) -> Option<Self> {
        Some(match name {
            b"char" | b"int8" => Self::Int8,
            b"uchar" | b"uint8" => Self::Uint8,
            b"short" | b"int16" => Self::Int16,
            b"ushort" | b"uint16" => Self::Uint16,
            b"int" | b"int32" => Self::Int32,
            b"uint" | b"uint32" => Self::Uint32,
            b"float" | b"float32" => Self::Float32,
            b"double" | b"float64" => Self::Float64,
            _ => return None,
        })
    }

    /// Bytes one value takes in a binary file.
    pub(crate) const fn size(self) -> usize {
        match self {
            Self::Int8 | Self::Uint8 => 1,
            Self::Int16 | Self::Uint16 => 2,
            Self::Int32 | Self::Uint32 | Self::Float32 => 4,
            Self::Float64 => 8,
        }
    }

    pub(crate) const fn is_integer(self) -> bool {
        !matches!(self, Self::Float32 | Self::Float64)
    }

    /// Whether `value`, read from ASCII text, is one this type can hold: an
    /// integer type takes a whole number within its range.
    pub(crate) fn holds(self, value: f64) -> bool {
        let (low, high) = match self {
            Self::Int8 => (f64::from(i8::MIN), f64::from(i8::MAX)),
            Self::Uint8 => (0.0, f64::from(u8::MAX)),
            Self::Int16 => (f64::from(i16::MIN), f64::from(i16::MAX)),
            Self::Uint16 => (0.0, f64::from(u16::MAX)),
            Self::Int32 => (f64::from(i32::MIN), f64::from(i32::MAX)),
            Self::Uint32 => (0.0, f64::from(u32::MAX)),
            Self::Float32 | Self::Float64 => return true,
        };
        value.fract() == 0.0 && (low..=high).contains(&value)
    }

    /// The value `bytes` (exactly [`PlyScalar::size`] of them) hold, as a
    /// number and as the text the tree records.
    pub(crate) fn decode(self, bytes: &[u8], order: ByteOrder) -> (f64, String) {
        fn array<const N: usize>(bytes: &[u8], order: ByteOrder) -> [u8; N] {
            let mut array = [0; N];
            array.copy_from_slice(bytes);
            if order == ByteOrder::Big {
                array.reverse();
            }
            array
        }
        macro_rules! decode {
            ($type:ty, $size:literal) => {{
                let value = <$type>::from_le_bytes(array::<$size>(bytes, order));
                (value as f64, value.to_string())
            }};
        }
        match self {
            Self::Int8 => decode!(i8, 1),
            Self::Uint8 => decode!(u8, 1),
            Self::Int16 => decode!(i16, 2),
            Self::Uint16 => decode!(u16, 2),
            Self::Int32 => decode!(i32, 4),
            Self::Uint32 => decode!(u32, 4),
            Self::Float32 => {
                let value = f32::from_le_bytes(array::<4>(bytes, order));
                (f64::from(value), value.to_string())
            }
            Self::Float64 => decode!(f64, 8),
        }
    }
}
