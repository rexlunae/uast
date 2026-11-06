//! One entry of a tokenizer's vocabulary.

use serde::{Deserialize, Serialize};

/// One token and the id that addresses it.
///
/// The id is the fact a generic JSON tree loses: the vocabulary is written either as a list, where a
/// token's id *is* its position, or as a map from token to id — and in both cases the number is how
/// the model is addressed, not a second spelling of the token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenizerToken {
    /// The id the model gives this token.
    pub id: u32,
    /// The token itself, which is text rather than a word: it may be a fragment, a byte marker or
    /// a space-prefixed piece.
    pub text: String,
}

impl TokenizerToken {
    /// Whether the token is a whole word, going by its leading character.
    ///
    /// A vocabulary is full of fragments — `▁the` is the word `the` prefixed with a marker, and
    /// `ing` is a suffix — so this answers for the shape of the token, not for what it means.
    pub fn starts_with_marker(&self, marker: char) -> bool {
        self.text.starts_with(marker)
    }
}

#[cfg(test)]
mod tests {
    use super::TokenizerToken;

    #[test]
    fn a_token_is_its_id_and_its_text() {
        let token = TokenizerToken {
            id: 220,
            text: "\u{2581}the".to_string(),
        };

        assert_eq!(token.id, 220);
        assert!(token.starts_with_marker('\u{2581}'));
        assert!(!token.starts_with_marker('#'));
    }
}
