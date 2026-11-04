//! The numeric types a safetensors header can declare.

use std::fmt;

use serde::{Deserialize, Serialize};

/// The dtype of one tensor in a safetensors header.
///
/// The header spells the type as a name, and the names are a closed set that
/// includes types most languages have no scalar for: `F8_E4M3` is an 8-bit
/// float, `F8_E8M0` is an exponent with no mantissa, and `BF16` is a truncated
/// 32-bit float. A name this repository does not know is still carried, because
/// the format's owners add types and a reader should not refuse a checkpoint
/// over one.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SafetensorsDtype {
    Bool,
    U8,
    I8,
    I16,
    U16,
    F16,
    Bf16,
    I32,
    U32,
    F32,
    F64,
    I64,
    U64,
    /// An 8-bit float with 5 exponent and 2 mantissa bits.
    F8E5M2,
    /// An 8-bit float with 4 exponent and 3 mantissa bits: the one FP8
    /// checkpoints store weights in.
    F8E4M3,
    /// An 8-bit exponent with no mantissa: the scale of a block-quantized
    /// tensor.
    F8E8M0,
    /// A dtype this repository has no name for, carried as the header spelled it.
    Other(String),
}

impl SafetensorsDtype {
    /// The dtype a header name names.
    pub fn from_name(name: &str) -> Self {
        match name {
            "BOOL" => Self::Bool,
            "U8" => Self::U8,
            "I8" => Self::I8,
            "I16" => Self::I16,
            "U16" => Self::U16,
            "F16" => Self::F16,
            "BF16" => Self::Bf16,
            "I32" => Self::I32,
            "U32" => Self::U32,
            "F32" => Self::F32,
            "F64" => Self::F64,
            "I64" => Self::I64,
            "U64" => Self::U64,
            "F8_E5M2" => Self::F8E5M2,
            "F8_E4M3" => Self::F8E4M3,
            "F8_E8M0" => Self::F8E8M0,
            other => Self::Other(other.to_string()),
        }
    }

    /// The name the header spells this dtype with.
    pub fn name(&self) -> &str {
        match self {
            Self::Bool => "BOOL",
            Self::U8 => "U8",
            Self::I8 => "I8",
            Self::I16 => "I16",
            Self::U16 => "U16",
            Self::F16 => "F16",
            Self::Bf16 => "BF16",
            Self::I32 => "I32",
            Self::U32 => "U32",
            Self::F32 => "F32",
            Self::F64 => "F64",
            Self::I64 => "I64",
            Self::U64 => "U64",
            Self::F8E5M2 => "F8_E5M2",
            Self::F8E4M3 => "F8_E4M3",
            Self::F8E8M0 => "F8_E8M0",
            Self::Other(name) => name,
        }
    }

    /// The bytes one value of this dtype occupies, when the dtype stores one
    /// value per byte or more.
    ///
    /// Returns `None` for a dtype this repository cannot size. That is not the
    /// same as "one byte": a packed 4-bit dtype stores two values per byte, and
    /// the header's shape then counts values while the range counts bytes.
    pub const fn bytes_per_value(&self) -> Option<u64> {
        Some(match self {
            Self::Bool | Self::U8 | Self::I8 | Self::F8E5M2 | Self::F8E4M3 | Self::F8E8M0 => 1,
            Self::I16 | Self::U16 | Self::F16 | Self::Bf16 => 2,
            Self::I32 | Self::U32 | Self::F32 => 4,
            Self::I64 | Self::U64 | Self::F64 => 8,
            Self::Other(_) => return None,
        })
    }

    /// Whether the dtype stores a float rather than an integer or a boolean.
    pub const fn is_float(&self) -> bool {
        matches!(
            self,
            Self::F16
                | Self::Bf16
                | Self::F32
                | Self::F64
                | Self::F8E5M2
                | Self::F8E4M3
                | Self::F8E8M0
        )
    }
}

impl fmt::Display for SafetensorsDtype {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::SafetensorsDtype;

    #[test]
    fn the_dtypes_of_the_checkpoints_round_trip() {
        // The dtypes the checkpoints under /tank/share/models declare.
        for name in ["BF16", "F32", "F8_E4M3", "F8_E8M0", "I8"] {
            let dtype = SafetensorsDtype::from_name(name);
            assert_eq!(dtype.name(), name);
            assert_ne!(dtype, SafetensorsDtype::Other(name.to_string()));
        }
    }

    #[test]
    fn an_unknown_dtype_keeps_its_name() {
        let dtype = SafetensorsDtype::from_name("F4_E2M1");
        assert_eq!(dtype, SafetensorsDtype::Other("F4_E2M1".to_string()));
        assert_eq!(dtype.name(), "F4_E2M1");
        // A packed dtype has no whole number of bytes per value.
        assert_eq!(dtype.bytes_per_value(), None);
    }

    #[test]
    fn a_value_costs_what_its_dtype_says() {
        assert_eq!(SafetensorsDtype::F8E4M3.bytes_per_value(), Some(1));
        assert_eq!(SafetensorsDtype::Bf16.bytes_per_value(), Some(2));
        assert_eq!(SafetensorsDtype::F32.bytes_per_value(), Some(4));
        assert_eq!(SafetensorsDtype::F64.bytes_per_value(), Some(8));
        assert!(SafetensorsDtype::F8E8M0.is_float());
        assert!(!SafetensorsDtype::I8.is_float());
    }
}
