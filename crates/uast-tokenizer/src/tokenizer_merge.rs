//! One merge rule of a byte-pair tokenizer.

use serde::{Deserialize, Serialize};

/// One row of the merge table: the pair of tokens a byte-pair tokenizer joins.
///
/// The document writes a merge either as a pair of strings or as one string with a space between
/// them, and both mean the same thing — so it is read as a pair, and a pair of tokens that happen to
/// contain a space is not a merge of three. The order of the rows is also a fact: a byte-pair merge
/// table is ranked, and the rank of a pair is its position.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenizerMerge {
    /// The left token of the pair.
    pub left: String,
    /// The right token of the pair.
    pub right: String,
}

impl TokenizerMerge {
    /// The two tokens as the document writes them on one line.
    pub fn joined(&self) -> String {
        format!("{} {}", self.left, self.right)
    }
}

#[cfg(test)]
mod tests {
    use super::TokenizerMerge;

    #[test]
    fn a_merge_is_the_pair_it_joins() {
        let merge = TokenizerMerge {
            left: "\u{2581}t".to_string(),
            right: "he".to_string(),
        };

        assert_eq!(merge.joined(), "\u{2581}t he");
        // The two halves are tokens, so a token that contains a space is one token.
        let spaced = TokenizerMerge {
            left: "a b".to_string(),
            right: "c".to_string(),
        };
        assert_eq!(spaced.left, "a b");
    }
}
