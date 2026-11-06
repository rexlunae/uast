//! The reading limits a tokenizer's document states.

use serde::{Deserialize, Serialize};

/// The limits a document sets on reading text with the tokenizer.
///
/// These are defaults a caller may override, but they are facts the release states — a model trained
/// at 1 048 576 tokens and one at 2 048 are different machines — so they are read rather than
/// assumed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenizerLimits {
    /// The longest a sequence may be before it is truncated, when a length is set.
    pub truncation_max_length: Option<u64>,
    /// How many tokens a padded batch is brought up to, when padding has a length.
    pub padding_length: Option<u64>,
    /// The token padding uses.
    pub padding_pad_id: Option<u32>,
}

impl TokenizerLimits {
    /// The limits of a document that states none, which is a tokenizer with no default.
    pub const NONE: Self = Self {
        truncation_max_length: None,
        padding_length: None,
        padding_pad_id: None,
    };

    /// Whether the document states any limit at all.
    pub const fn is_empty(&self) -> bool {
        self.truncation_max_length.is_none()
            && self.padding_length.is_none()
            && self.padding_pad_id.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::TokenizerLimits;

    #[test]
    fn limits_are_either_stated_or_not() {
        assert!(TokenizerLimits::NONE.is_empty());

        let stated = TokenizerLimits {
            truncation_max_length: Some(1_048_576),
            ..TokenizerLimits::NONE
        };
        assert!(!stated.is_empty());
        assert_eq!(stated.truncation_max_length, Some(1_048_576));
        assert_eq!(stated.padding_length, None);
    }
}
