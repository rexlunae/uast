//! The numeric types a GGUF tensor can declare.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::GgufBlock;

/// The numeric type a GGUF tensor declares.
///
/// The container numbers its tensor types, and the numbers are a closed set with
/// meaning: `12` is `Q4_K`, `30` is `BF16`, `39` is `MXFP4`. A reader holding a
/// tree can only say what a tensor holds if it knows that set, so the set is a
/// type here rather than an integer in an attribute.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GgufTensorType {
    F32,
    F16,
    Q4_0,
    Q4_1,
    Q5_0,
    Q5_1,
    Q8_0,
    Q8_1,
    Q2K,
    Q3K,
    Q4K,
    Q5K,
    Q6K,
    Q8K,
    Iq2Xxs,
    Iq2Xs,
    Iq3Xxs,
    Iq1S,
    Iq4Nl,
    Iq3S,
    Iq2S,
    Iq4Xs,
    I8,
    I16,
    I32,
    I64,
    F64,
    Iq1M,
    Bf16,
    Q4_0_4_4,
    Q4_0_4_8,
    Q4_0_8_8,
    Tq1_0,
    Tq2_0,
    Mxfp4,
    /// A type code this repository has no name or layout for.
    ///
    /// The format's set is extensible by its owner, so an unknown code is not an
    /// error: it is a tensor whose type this reader cannot describe further.
    Other(u32),
}

impl GgufTensorType {
    /// The type a tensor-type code names.
    pub const fn from_code(code: u32) -> Self {
        match code {
            0 => Self::F32,
            1 => Self::F16,
            2 => Self::Q4_0,
            3 => Self::Q4_1,
            6 => Self::Q5_0,
            7 => Self::Q5_1,
            8 => Self::Q8_0,
            9 => Self::Q8_1,
            10 => Self::Q2K,
            11 => Self::Q3K,
            12 => Self::Q4K,
            13 => Self::Q5K,
            14 => Self::Q6K,
            15 => Self::Q8K,
            16 => Self::Iq2Xxs,
            17 => Self::Iq2Xs,
            18 => Self::Iq3Xxs,
            19 => Self::Iq1S,
            20 => Self::Iq4Nl,
            21 => Self::Iq3S,
            22 => Self::Iq2S,
            23 => Self::Iq4Xs,
            24 => Self::I8,
            25 => Self::I16,
            26 => Self::I32,
            27 => Self::I64,
            28 => Self::F64,
            29 => Self::Iq1M,
            30 => Self::Bf16,
            31 => Self::Q4_0_4_4,
            32 => Self::Q4_0_4_8,
            33 => Self::Q4_0_8_8,
            34 => Self::Tq1_0,
            35 => Self::Tq2_0,
            39 => Self::Mxfp4,
            other => Self::Other(other),
        }
    }

    /// The code this type is written as.
    pub const fn code(self) -> u32 {
        match self {
            Self::F32 => 0,
            Self::F16 => 1,
            Self::Q4_0 => 2,
            Self::Q4_1 => 3,
            Self::Q5_0 => 6,
            Self::Q5_1 => 7,
            Self::Q8_0 => 8,
            Self::Q8_1 => 9,
            Self::Q2K => 10,
            Self::Q3K => 11,
            Self::Q4K => 12,
            Self::Q5K => 13,
            Self::Q6K => 14,
            Self::Q8K => 15,
            Self::Iq2Xxs => 16,
            Self::Iq2Xs => 17,
            Self::Iq3Xxs => 18,
            Self::Iq1S => 19,
            Self::Iq4Nl => 20,
            Self::Iq3S => 21,
            Self::Iq2S => 22,
            Self::Iq4Xs => 23,
            Self::I8 => 24,
            Self::I16 => 25,
            Self::I32 => 26,
            Self::I64 => 27,
            Self::F64 => 28,
            Self::Iq1M => 29,
            Self::Bf16 => 30,
            Self::Q4_0_4_4 => 31,
            Self::Q4_0_4_8 => 32,
            Self::Q4_0_8_8 => 33,
            Self::Tq1_0 => 34,
            Self::Tq2_0 => 35,
            Self::Mxfp4 => 39,
            Self::Other(code) => code,
        }
    }

    /// The canonical name, which is the `type` attribute the tree carries.
    pub const fn name(self) -> Option<&'static str> {
        Some(match self {
            Self::F32 => "F32",
            Self::F16 => "F16",
            Self::Q4_0 => "Q4_0",
            Self::Q4_1 => "Q4_1",
            Self::Q5_0 => "Q5_0",
            Self::Q5_1 => "Q5_1",
            Self::Q8_0 => "Q8_0",
            Self::Q8_1 => "Q8_1",
            Self::Q2K => "Q2_K",
            Self::Q3K => "Q3_K",
            Self::Q4K => "Q4_K",
            Self::Q5K => "Q5_K",
            Self::Q6K => "Q6_K",
            Self::Q8K => "Q8_K",
            Self::Iq2Xxs => "IQ2_XXS",
            Self::Iq2Xs => "IQ2_XS",
            Self::Iq3Xxs => "IQ3_XXS",
            Self::Iq1S => "IQ1_S",
            Self::Iq4Nl => "IQ4_NL",
            Self::Iq3S => "IQ3_S",
            Self::Iq2S => "IQ2_S",
            Self::Iq4Xs => "IQ4_XS",
            Self::I8 => "I8",
            Self::I16 => "I16",
            Self::I32 => "I32",
            Self::I64 => "I64",
            Self::F64 => "F64",
            Self::Iq1M => "IQ1_M",
            Self::Bf16 => "BF16",
            Self::Q4_0_4_4 => "Q4_0_4_4",
            Self::Q4_0_4_8 => "Q4_0_4_8",
            Self::Q4_0_8_8 => "Q4_0_8_8",
            Self::Tq1_0 => "TQ1_0",
            Self::Tq2_0 => "TQ2_0",
            Self::Mxfp4 => "MXFP4",
            Self::Other(_) => return None,
        })
    }

    /// The type a name names, the inverse of [`GgufTensorType::name`].
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "F32" => Self::F32,
            "F16" => Self::F16,
            "Q4_0" => Self::Q4_0,
            "Q4_1" => Self::Q4_1,
            "Q5_0" => Self::Q5_0,
            "Q5_1" => Self::Q5_1,
            "Q8_0" => Self::Q8_0,
            "Q8_1" => Self::Q8_1,
            "Q2_K" => Self::Q2K,
            "Q3_K" => Self::Q3K,
            "Q4_K" => Self::Q4K,
            "Q5_K" => Self::Q5K,
            "Q6_K" => Self::Q6K,
            "Q8_K" => Self::Q8K,
            "IQ2_XXS" => Self::Iq2Xxs,
            "IQ2_XS" => Self::Iq2Xs,
            "IQ3_XXS" => Self::Iq3Xxs,
            "IQ1_S" => Self::Iq1S,
            "IQ4_NL" => Self::Iq4Nl,
            "IQ3_S" => Self::Iq3S,
            "IQ2_S" => Self::Iq2S,
            "IQ4_XS" => Self::Iq4Xs,
            "I8" => Self::I8,
            "I16" => Self::I16,
            "I32" => Self::I32,
            "I64" => Self::I64,
            "F64" => Self::F64,
            "IQ1_M" => Self::Iq1M,
            "BF16" => Self::Bf16,
            "Q4_0_4_4" => Self::Q4_0_4_4,
            "Q4_0_4_8" => Self::Q4_0_4_8,
            "Q4_0_8_8" => Self::Q4_0_8_8,
            "TQ1_0" => Self::Tq1_0,
            "TQ2_0" => Self::Tq2_0,
            "MXFP4" => Self::Mxfp4,
            _ => return None,
        })
    }

    /// The storage block this type is built from, when its layout is known here.
    ///
    /// The unquantized types and the k-quants are described; the i-quant and
    /// ternary layouts (`IQ*`, `TQ*`) are not, and return `None` rather than a
    /// guess. A caller that needs an extent for those can take the difference
    /// between consecutive tensor offsets.
    pub const fn block(self) -> Option<GgufBlock> {
        Some(match self {
            Self::F32 => GgufBlock::new(1, 4),
            Self::F16 | Self::Bf16 | Self::I16 => GgufBlock::new(1, 2),
            Self::F64 | Self::I64 => GgufBlock::new(1, 8),
            Self::I8 => GgufBlock::new(1, 1),
            Self::I32 => GgufBlock::new(1, 4),
            Self::Q4_0 | Self::Iq4Nl => GgufBlock::new(32, 18),
            Self::Q4_1 => GgufBlock::new(32, 20),
            Self::Q5_0 => GgufBlock::new(32, 22),
            Self::Q5_1 => GgufBlock::new(32, 24),
            Self::Q8_0 => GgufBlock::new(32, 34),
            Self::Q8_1 => GgufBlock::new(32, 36),
            Self::Mxfp4 => GgufBlock::new(32, 17),
            Self::Q2K => GgufBlock::new(256, 84),
            Self::Q3K => GgufBlock::new(256, 110),
            Self::Q4K => GgufBlock::new(256, 144),
            Self::Q5K => GgufBlock::new(256, 176),
            Self::Q6K => GgufBlock::new(256, 210),
            Self::Q8K => GgufBlock::new(256, 292),
            _ => return None,
        })
    }

    /// The byte extent of a tensor of this type holding `values` values.
    pub const fn bytes_for(self, values: u64) -> Option<u64> {
        let block = match self.block() {
            Some(block) => block,
            None => return None,
        };
        if !values.is_multiple_of(block.values) {
            return None;
        }
        (values / block.values).checked_mul(block.bytes)
    }

    /// Whether the type stores its values in blocks of more than one.
    pub const fn is_quantized(self) -> bool {
        match self.block() {
            Some(block) => block.values > 1,
            None => true,
        }
    }
}

impl fmt::Display for GgufTensorType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.name() {
            Some(name) => f.write_str(name),
            None => write!(f, "UNKNOWN({})", self.code()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::GgufTensorType;

    const NAMED: [GgufTensorType; 35] = [
        GgufTensorType::F32,
        GgufTensorType::F16,
        GgufTensorType::Q4_0,
        GgufTensorType::Q4_1,
        GgufTensorType::Q5_0,
        GgufTensorType::Q5_1,
        GgufTensorType::Q8_0,
        GgufTensorType::Q8_1,
        GgufTensorType::Q2K,
        GgufTensorType::Q3K,
        GgufTensorType::Q4K,
        GgufTensorType::Q5K,
        GgufTensorType::Q6K,
        GgufTensorType::Q8K,
        GgufTensorType::Iq2Xxs,
        GgufTensorType::Iq2Xs,
        GgufTensorType::Iq3Xxs,
        GgufTensorType::Iq1S,
        GgufTensorType::Iq4Nl,
        GgufTensorType::Iq3S,
        GgufTensorType::Iq2S,
        GgufTensorType::Iq4Xs,
        GgufTensorType::I8,
        GgufTensorType::I16,
        GgufTensorType::I32,
        GgufTensorType::I64,
        GgufTensorType::F64,
        GgufTensorType::Iq1M,
        GgufTensorType::Bf16,
        GgufTensorType::Q4_0_4_4,
        GgufTensorType::Q4_0_4_8,
        GgufTensorType::Q4_0_8_8,
        GgufTensorType::Tq1_0,
        GgufTensorType::Tq2_0,
        GgufTensorType::Mxfp4,
    ];

    #[test]
    fn types_round_trip_through_their_codes_and_names() {
        for tensor_type in NAMED {
            assert_eq!(
                GgufTensorType::from_code(tensor_type.code()),
                tensor_type,
                "{tensor_type}"
            );
            let name = tensor_type.name().expect("a name");
            assert_eq!(GgufTensorType::from_name(name), Some(tensor_type));
            assert_eq!(tensor_type.to_string(), name);
        }
    }

    #[test]
    fn the_codes_are_the_ones_the_containers_carry() {
        // The codes the checkpoints under /tank/share/models actually use.
        assert_eq!(GgufTensorType::from_code(0), GgufTensorType::F32);
        assert_eq!(GgufTensorType::from_code(1), GgufTensorType::F16);
        assert_eq!(GgufTensorType::from_code(8), GgufTensorType::Q8_0);
        assert_eq!(GgufTensorType::from_code(10), GgufTensorType::Q2K);
        assert_eq!(GgufTensorType::from_code(12), GgufTensorType::Q4K);
        assert_eq!(GgufTensorType::from_code(14), GgufTensorType::Q6K);
        assert_eq!(GgufTensorType::from_code(30), GgufTensorType::Bf16);
        assert_eq!(GgufTensorType::from_code(39), GgufTensorType::Mxfp4);
    }

    #[test]
    fn an_unknown_code_is_carried_rather_than_refused() {
        let other = GgufTensorType::from_code(77);
        assert_eq!(other, GgufTensorType::Other(77));
        assert_eq!(other.code(), 77);
        assert_eq!(other.name(), None);
        assert_eq!(other.to_string(), "UNKNOWN(77)");
        assert_eq!(other.block(), None);
        assert_eq!(other.bytes_for(256), None);
    }

    #[test]
    fn a_quantized_tensor_has_a_byte_extent() {
        // 4096 values of Q4_K: 16 blocks of 256 values in 144 bytes.
        assert_eq!(GgufTensorType::Q4K.bytes_for(4096), Some(2304));
        assert_eq!(GgufTensorType::F32.bytes_for(4096), Some(16_384));
        // A shape that does not fill whole blocks has no extent.
        assert_eq!(GgufTensorType::Q6K.bytes_for(100), None);
        assert!(GgufTensorType::Q4K.is_quantized());
        assert!(!GgufTensorType::F32.is_quantized());
    }
}
