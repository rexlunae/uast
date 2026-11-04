//! The quantization an entire GGUF container is written in.

use std::fmt;

use serde::{Deserialize, Serialize};

/// What a checkpoint declares itself to be quantized as.
///
/// `general.file_type` is a small integer from a table the format owns: `15` is
/// `Q4_K_M`, `12` is `Q3_K_M`, `30` is `IQ4_XS`. The table is a closed set with
/// meaning, so it is a type here and the tree carries the name — otherwise a
/// reader holding a `15` has to ship someone else's enum to say what the file is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GgufFileType {
    AllF32,
    MostlyF16,
    MostlyQ4_0,
    MostlyQ4_1,
    MostlyQ8_0,
    MostlyQ5_0,
    MostlyQ5_1,
    MostlyQ2K,
    MostlyQ3KS,
    MostlyQ3KM,
    MostlyQ3KL,
    MostlyQ4KS,
    MostlyQ4KM,
    MostlyQ5KS,
    MostlyQ5KM,
    MostlyQ6K,
    MostlyIq2Xxs,
    MostlyIq2Xs,
    MostlyQ2KS,
    MostlyIq3Xs,
    MostlyIq3Xxs,
    MostlyIq1S,
    MostlyIq4Nl,
    MostlyIq3S,
    MostlyIq3M,
    MostlyIq2S,
    MostlyIq2M,
    MostlyIq4Xs,
    MostlyIq1M,
    MostlyBf16,
    MostlyQ4_0_4_4,
    MostlyQ4_0_4_8,
    MostlyQ4_0_8_8,
    MostlyTq1_0,
    MostlyTq2_0,
    /// A code this repository has no name for.
    Other(u32),
}

impl GgufFileType {
    /// The type a code names.
    pub const fn from_code(code: u32) -> Self {
        match code {
            0 => Self::AllF32,
            1 => Self::MostlyF16,
            2 => Self::MostlyQ4_0,
            3 => Self::MostlyQ4_1,
            7 => Self::MostlyQ8_0,
            8 => Self::MostlyQ5_0,
            9 => Self::MostlyQ5_1,
            10 => Self::MostlyQ2K,
            11 => Self::MostlyQ3KS,
            12 => Self::MostlyQ3KM,
            13 => Self::MostlyQ3KL,
            14 => Self::MostlyQ4KS,
            15 => Self::MostlyQ4KM,
            16 => Self::MostlyQ5KS,
            17 => Self::MostlyQ5KM,
            18 => Self::MostlyQ6K,
            19 => Self::MostlyIq2Xxs,
            20 => Self::MostlyIq2Xs,
            21 => Self::MostlyQ2KS,
            22 => Self::MostlyIq3Xs,
            23 => Self::MostlyIq3Xxs,
            24 => Self::MostlyIq1S,
            25 => Self::MostlyIq4Nl,
            26 => Self::MostlyIq3S,
            27 => Self::MostlyIq3M,
            28 => Self::MostlyIq2S,
            29 => Self::MostlyIq2M,
            30 => Self::MostlyIq4Xs,
            31 => Self::MostlyIq1M,
            32 => Self::MostlyBf16,
            33 => Self::MostlyQ4_0_4_4,
            34 => Self::MostlyQ4_0_4_8,
            35 => Self::MostlyQ4_0_8_8,
            36 => Self::MostlyTq1_0,
            37 => Self::MostlyTq2_0,
            other => Self::Other(other),
        }
    }

    /// The code this type is written as.
    pub const fn code(self) -> u32 {
        match self {
            Self::AllF32 => 0,
            Self::MostlyF16 => 1,
            Self::MostlyQ4_0 => 2,
            Self::MostlyQ4_1 => 3,
            Self::MostlyQ8_0 => 7,
            Self::MostlyQ5_0 => 8,
            Self::MostlyQ5_1 => 9,
            Self::MostlyQ2K => 10,
            Self::MostlyQ3KS => 11,
            Self::MostlyQ3KM => 12,
            Self::MostlyQ3KL => 13,
            Self::MostlyQ4KS => 14,
            Self::MostlyQ4KM => 15,
            Self::MostlyQ5KS => 16,
            Self::MostlyQ5KM => 17,
            Self::MostlyQ6K => 18,
            Self::MostlyIq2Xxs => 19,
            Self::MostlyIq2Xs => 20,
            Self::MostlyQ2KS => 21,
            Self::MostlyIq3Xs => 22,
            Self::MostlyIq3Xxs => 23,
            Self::MostlyIq1S => 24,
            Self::MostlyIq4Nl => 25,
            Self::MostlyIq3S => 26,
            Self::MostlyIq3M => 27,
            Self::MostlyIq2S => 28,
            Self::MostlyIq2M => 29,
            Self::MostlyIq4Xs => 30,
            Self::MostlyIq1M => 31,
            Self::MostlyBf16 => 32,
            Self::MostlyQ4_0_4_4 => 33,
            Self::MostlyQ4_0_4_8 => 34,
            Self::MostlyQ4_0_8_8 => 35,
            Self::MostlyTq1_0 => 36,
            Self::MostlyTq2_0 => 37,
            Self::Other(code) => code,
        }
    }

    /// The canonical name, which is the text the tree carries.
    pub const fn name(self) -> Option<&'static str> {
        Some(match self {
            Self::AllF32 => "ALL_F32",
            Self::MostlyF16 => "MOSTLY_F16",
            Self::MostlyQ4_0 => "MOSTLY_Q4_0",
            Self::MostlyQ4_1 => "MOSTLY_Q4_1",
            Self::MostlyQ8_0 => "MOSTLY_Q8_0",
            Self::MostlyQ5_0 => "MOSTLY_Q5_0",
            Self::MostlyQ5_1 => "MOSTLY_Q5_1",
            Self::MostlyQ2K => "MOSTLY_Q2_K",
            Self::MostlyQ3KS => "MOSTLY_Q3_K_S",
            Self::MostlyQ3KM => "MOSTLY_Q3_K_M",
            Self::MostlyQ3KL => "MOSTLY_Q3_K_L",
            Self::MostlyQ4KS => "MOSTLY_Q4_K_S",
            Self::MostlyQ4KM => "MOSTLY_Q4_K_M",
            Self::MostlyQ5KS => "MOSTLY_Q5_K_S",
            Self::MostlyQ5KM => "MOSTLY_Q5_K_M",
            Self::MostlyQ6K => "MOSTLY_Q6_K",
            Self::MostlyIq2Xxs => "MOSTLY_IQ2_XXS",
            Self::MostlyIq2Xs => "MOSTLY_IQ2_XS",
            Self::MostlyQ2KS => "MOSTLY_Q2_K_S",
            Self::MostlyIq3Xs => "MOSTLY_IQ3_XS",
            Self::MostlyIq3Xxs => "MOSTLY_IQ3_XXS",
            Self::MostlyIq1S => "MOSTLY_IQ1_S",
            Self::MostlyIq4Nl => "MOSTLY_IQ4_NL",
            Self::MostlyIq3S => "MOSTLY_IQ3_S",
            Self::MostlyIq3M => "MOSTLY_IQ3_M",
            Self::MostlyIq2S => "MOSTLY_IQ2_S",
            Self::MostlyIq2M => "MOSTLY_IQ2_M",
            Self::MostlyIq4Xs => "MOSTLY_IQ4_XS",
            Self::MostlyIq1M => "MOSTLY_IQ1_M",
            Self::MostlyBf16 => "MOSTLY_BF16",
            Self::MostlyQ4_0_4_4 => "MOSTLY_Q4_0_4_4",
            Self::MostlyQ4_0_4_8 => "MOSTLY_Q4_0_4_8",
            Self::MostlyQ4_0_8_8 => "MOSTLY_Q4_0_8_8",
            Self::MostlyTq1_0 => "MOSTLY_TQ1_0",
            Self::MostlyTq2_0 => "MOSTLY_TQ2_0",
            Self::Other(_) => return None,
        })
    }

    /// The type a name names, the inverse of [`GgufFileType::name`].
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "ALL_F32" => Self::AllF32,
            "MOSTLY_F16" => Self::MostlyF16,
            "MOSTLY_Q4_0" => Self::MostlyQ4_0,
            "MOSTLY_Q4_1" => Self::MostlyQ4_1,
            "MOSTLY_Q8_0" => Self::MostlyQ8_0,
            "MOSTLY_Q5_0" => Self::MostlyQ5_0,
            "MOSTLY_Q5_1" => Self::MostlyQ5_1,
            "MOSTLY_Q2_K" => Self::MostlyQ2K,
            "MOSTLY_Q3_K_S" => Self::MostlyQ3KS,
            "MOSTLY_Q3_K_M" => Self::MostlyQ3KM,
            "MOSTLY_Q3_K_L" => Self::MostlyQ3KL,
            "MOSTLY_Q4_K_S" => Self::MostlyQ4KS,
            "MOSTLY_Q4_K_M" => Self::MostlyQ4KM,
            "MOSTLY_Q5_K_S" => Self::MostlyQ5KS,
            "MOSTLY_Q5_K_M" => Self::MostlyQ5KM,
            "MOSTLY_Q6_K" => Self::MostlyQ6K,
            "MOSTLY_IQ2_XXS" => Self::MostlyIq2Xxs,
            "MOSTLY_IQ2_XS" => Self::MostlyIq2Xs,
            "MOSTLY_Q2_K_S" => Self::MostlyQ2KS,
            "MOSTLY_IQ3_XS" => Self::MostlyIq3Xs,
            "MOSTLY_IQ3_XXS" => Self::MostlyIq3Xxs,
            "MOSTLY_IQ1_S" => Self::MostlyIq1S,
            "MOSTLY_IQ4_NL" => Self::MostlyIq4Nl,
            "MOSTLY_IQ3_S" => Self::MostlyIq3S,
            "MOSTLY_IQ3_M" => Self::MostlyIq3M,
            "MOSTLY_IQ2_S" => Self::MostlyIq2S,
            "MOSTLY_IQ2_M" => Self::MostlyIq2M,
            "MOSTLY_IQ4_XS" => Self::MostlyIq4Xs,
            "MOSTLY_IQ1_M" => Self::MostlyIq1M,
            "MOSTLY_BF16" => Self::MostlyBf16,
            "MOSTLY_Q4_0_4_4" => Self::MostlyQ4_0_4_4,
            "MOSTLY_Q4_0_4_8" => Self::MostlyQ4_0_4_8,
            "MOSTLY_Q4_0_8_8" => Self::MostlyQ4_0_8_8,
            "MOSTLY_TQ1_0" => Self::MostlyTq1_0,
            "MOSTLY_TQ2_0" => Self::MostlyTq2_0,
            _ => return None,
        })
    }
}

impl fmt::Display for GgufFileType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.name() {
            Some(name) => f.write_str(name),
            None => write!(f, "UNKNOWN({})", self.code()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::GgufFileType;

    #[test]
    fn every_named_type_round_trips_through_its_code_and_name() {
        for code in 0..=37 {
            let file_type = GgufFileType::from_code(code);
            if file_type.name().is_none() {
                // The table has holes where older types were removed.
                assert_eq!(file_type, GgufFileType::Other(code));
                continue;
            }
            assert_eq!(GgufFileType::from_code(file_type.code()), file_type);
            let name = file_type.name().expect("a name");
            assert_eq!(GgufFileType::from_name(name), Some(file_type));
            assert_eq!(file_type.to_string(), name);
        }
    }

    #[test]
    fn the_codes_the_checkpoints_declare_are_named() {
        // The values the containers here actually carry.
        assert_eq!(GgufFileType::from_code(15), GgufFileType::MostlyQ4KM);
        assert_eq!(GgufFileType::from_code(15).name(), Some("MOSTLY_Q4_K_M"));
        assert_eq!(GgufFileType::from_code(12), GgufFileType::MostlyQ3KM);
        assert_eq!(GgufFileType::from_code(12).name(), Some("MOSTLY_Q3_K_M"));
    }

    #[test]
    fn an_unknown_code_is_carried_rather_than_refused() {
        let other = GgufFileType::from_code(99);
        assert_eq!(other, GgufFileType::Other(99));
        assert_eq!(other.name(), None);
        assert_eq!(other.to_string(), "UNKNOWN(99)");
    }
}
