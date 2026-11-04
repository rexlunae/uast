//! The token-type vocabulary a GGUF tokenizer declares.

use std::fmt;

use serde::{Deserialize, Serialize};

/// What one entry of a tokenizer's vocabulary is.
///
/// The container writes `tokenizer.ggml.token_type` as an array of small
/// integers, and the meanings are a closed set that lives in the format's own
/// tables: `1` is an ordinary piece, `3` a control token, `6` a byte. A reader
/// holding only a `1` has to ship that table to say anything, so the set is a
/// type here and the tree carries the name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GgufTokenType {
    /// An ordinary piece of text.
    Normal,
    /// The unknown-token entry.
    Unknown,
    /// A control token, such as a turn delimiter.
    Control,
    /// A token the file's author added by hand.
    UserDefined,
    /// An entry kept for a slot that is not used.
    Unused,
    /// One byte of a byte-level alphabet.
    Byte,
    /// A code this repository has no name for.
    Other(u32),
}

impl GgufTokenType {
    /// The type a code names.
    pub const fn from_code(code: u32) -> Self {
        match code {
            1 => Self::Normal,
            2 => Self::Unknown,
            3 => Self::Control,
            4 => Self::UserDefined,
            5 => Self::Unused,
            6 => Self::Byte,
            other => Self::Other(other),
        }
    }

    /// The code this type is written as.
    pub const fn code(self) -> u32 {
        match self {
            Self::Normal => 1,
            Self::Unknown => 2,
            Self::Control => 3,
            Self::UserDefined => 4,
            Self::Unused => 5,
            Self::Byte => 6,
            Self::Other(code) => code,
        }
    }

    /// The canonical name, which is the text the tree carries.
    pub const fn name(self) -> Option<&'static str> {
        Some(match self {
            Self::Normal => "normal",
            Self::Unknown => "unknown",
            Self::Control => "control",
            Self::UserDefined => "user_defined",
            Self::Unused => "unused",
            Self::Byte => "byte",
            Self::Other(_) => return None,
        })
    }

    /// The type a name names, the inverse of [`GgufTokenType::name`].
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "normal" => Self::Normal,
            "unknown" => Self::Unknown,
            "control" => Self::Control,
            "user_defined" => Self::UserDefined,
            "unused" => Self::Unused,
            "byte" => Self::Byte,
            _ => return None,
        })
    }
}

impl fmt::Display for GgufTokenType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.name() {
            Some(name) => f.write_str(name),
            None => write!(f, "UNKNOWN({})", self.code()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::GgufTokenType;

    const NAMED: [GgufTokenType; 6] = [
        GgufTokenType::Normal,
        GgufTokenType::Unknown,
        GgufTokenType::Control,
        GgufTokenType::UserDefined,
        GgufTokenType::Unused,
        GgufTokenType::Byte,
    ];

    #[test]
    fn types_round_trip_through_their_codes_and_names() {
        for token_type in NAMED {
            assert_eq!(
                GgufTokenType::from_code(token_type.code()),
                token_type,
                "{token_type}"
            );
            let name = token_type.name().expect("a name");
            assert_eq!(GgufTokenType::from_name(name), Some(token_type));
            assert_eq!(token_type.to_string(), name);
        }
    }

    #[test]
    fn the_codes_the_vocabularies_use_are_named() {
        // Qwen3-0.6B's vocabulary holds 1, 3, 4 and 5; the byte type is 6.
        assert_eq!(GgufTokenType::from_code(1), GgufTokenType::Normal);
        assert_eq!(GgufTokenType::from_code(3), GgufTokenType::Control);
        assert_eq!(GgufTokenType::from_code(4), GgufTokenType::UserDefined);
        assert_eq!(GgufTokenType::from_code(5), GgufTokenType::Unused);
        assert_eq!(GgufTokenType::from_code(6), GgufTokenType::Byte);
    }

    #[test]
    fn an_unknown_code_is_carried_rather_than_refused() {
        let other = GgufTokenType::from_code(9);
        assert_eq!(other, GgufTokenType::Other(9));
        assert_eq!(other.code(), 9);
        assert_eq!(other.name(), None);
        assert_eq!(other.to_string(), "UNKNOWN(9)");
        assert_eq!(GgufTokenType::from_name("piece"), None);
    }
}
