//! One entry of a tokenizer's vocabulary.

use serde::{Deserialize, Serialize};

/// One token and the id that addresses it.
///
/// The id is the fact a generic JSON tree loses: the vocabulary is written either as a list, where a
/// token's id *is* its position, or as a map from token to id — and in both cases the number is how
/// the model is addressed, not a second spelling of the token.
///
/// A **unigram** vocabulary states a third thing: the log-probability of each piece, which is how
/// that model chooses between segmentations. It is a float, so it is carried as a scaled integer —
/// millionths — which keeps the type comparable and exact to the precision a tokenizer's scores
/// actually use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenizerToken {
    /// The id the model gives this token.
    pub id: u32,
    /// The token itself, which is text rather than a word: it may be a fragment, a byte marker or
    /// a space-prefixed piece.
    pub text: String,
    /// The log-probability the vocabulary states, in millionths, when it states one.
    pub score_millionths: Option<i64>,
}

impl TokenizerToken {
    /// Whether the token is a whole word, going by its leading character.
    ///
    /// A vocabulary is full of fragments — `▁the` is the word `the` prefixed with a marker, and
    /// `ing` is a suffix — so this answers for the shape of the token, not for what it means.
    pub fn starts_with_marker(&self, marker: char) -> bool {
        self.text.starts_with(marker)
    }

    /// The score as the float the document wrote, when it wrote one.
    pub fn score(&self) -> Option<f64> {
        self.score_millionths
            .map(|score| score as f64 / 1_000_000.0)
    }
}

#[cfg(test)]
mod tests {
    use super::TokenizerToken;

    #[test]
    fn a_token_is_its_id_and_its_text() {
        let token = TokenizerToken {
            id: 220,
            text: "▁the".to_string(),
            score_millionths: None,
        };

        assert_eq!(token.id, 220);
        assert!(token.starts_with_marker('▁'));
        assert!(!token.starts_with_marker('#'));
        assert_eq!(token.score(), None);
    }

    #[test]
    fn a_unigrams_score_survives_as_a_scaled_integer() {
        // The score is a log-probability, so it must be exact enough that two vocabularies stating
        // different ones are different vocabularies.
        let token = TokenizerToken {
            id: 3,
            text: "▁the".to_string(),
            score_millionths: Some(-4_605_170),
        };

        assert_eq!(token.score(), Some(-4.60517));
        assert_eq!(
            TokenizerToken {
                score_millionths: Some(-4_605_171),
                ..token.clone()
            },
            TokenizerToken {
                score_millionths: Some(-4_605_171),
                ..token
            }
        );
    }
}
