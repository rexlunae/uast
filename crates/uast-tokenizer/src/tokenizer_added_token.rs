//! One added token: a string the vocabulary appends with its own flags.

use serde::{Deserialize, Serialize};

/// A token the tokenizer adds on top of its vocabulary, with the flags that say when it matches.
///
/// Added tokens are how a model gets `<\u{ff5c}begin\u{2581}of\u{2581}sentence\u{ff5c}>` and every other special string. They are
/// not ordinary vocabulary entries: each carries seven facts that decide where it is recognised, and
/// a reader that kept only the string would lose the reason two tokenizers over the same vocabulary
/// split the same text differently.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenizerAddedToken {
    /// The id the model gives it, which is usually past the vocabulary.
    pub id: u32,
    /// The string itself.
    pub content: String,
    /// Whether it may only match a whole word.
    pub single_word: bool,
    /// Whether a space before it is absorbed.
    pub lstrip: bool,
    /// Whether a space after it is absorbed.
    pub rstrip: bool,
    /// Whether it is matched after the normalizer rather than before.
    pub normalized: bool,
    /// Whether it is a special token, which is a claim about the model rather than about matching.
    pub special: bool,
}

impl TokenizerAddedToken {
    /// Whether any of the flags changes how the token matches.
    ///
    /// A token with none of them matches by its own characters alone, which is the case that needs
    /// no thought; the ones with a flag are where two tokenizers can disagree.
    pub fn is_flagged(&self) -> bool {
        self.single_word || self.lstrip || self.rstrip || self.normalized
    }
}

#[cfg(test)]
mod tests {
    use super::TokenizerAddedToken;

    #[test]
    fn a_token_says_how_it_matches_as_well_as_what_it_says() {
        let special = TokenizerAddedToken {
            id: 0,
            content: "<\u{ff5c}end\u{2581}of\u{2581}sentence\u{ff5c}>".to_string(),
            single_word: false,
            lstrip: false,
            rstrip: false,
            normalized: false,
            special: true,
        };

        // Special is a claim about the model, not about matching, so it is not one of the flags
        // that changes how the string is recognised.
        assert!(!special.is_flagged());
        assert!(special.special);

        let absorbing = TokenizerAddedToken {
            lstrip: true,
            ..special
        };
        assert!(absorbing.is_flagged());
    }
}
