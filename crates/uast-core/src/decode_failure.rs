use serde::{Deserialize, Serialize};

/// The specific way a byte sequence failed to decode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DecodeFailure {
    /// The bytes are not valid UTF-8.
    InvalidUtf8,
    /// A UTF-16 surrogate is missing its pair.
    UnpairedSurrogate,
    /// A value does not map to a Unicode scalar value.
    InvalidScalar,
    /// The final code unit is incomplete.
    TruncatedUnit,
    /// A byte falls outside 7-bit ASCII.
    NotAscii,
}

impl std::fmt::Display for DecodeFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let message = match self {
            Self::InvalidUtf8 => "invalid UTF-8 sequence",
            Self::UnpairedSurrogate => "unpaired surrogate",
            Self::InvalidScalar => "value outside the Unicode scalar range",
            Self::TruncatedUnit => "truncated code unit",
            Self::NotAscii => "byte outside 7-bit ASCII",
        };
        f.write_str(message)
    }
}
