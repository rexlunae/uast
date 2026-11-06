//! Which algorithm reads a tokenizer's vocabulary.

use serde::{Deserialize, Serialize};

/// The model a `tokenizer.json` says its vocabulary is read by.
///
/// The vocabulary and the merges are data; the algorithm is what makes them a tokenizer, and it is
/// a closed set of four in the format that writes this document. Reading it as a string would leave
/// a reader to look up whether `"WordPiece"` and `"wordpiece"` mean the same thing, so the set is a
/// type and its constructor knows the spellings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TokenizerModelKind {
    /// Byte-pair encoding: merges applied to a character-level vocabulary.
    Bpe,
    /// SentencePiece's unigram language model.
    Unigram,
    /// WordPiece, as BERT uses.
    WordPiece,
    /// Whole words from the vocabulary, with no sub-word units.
    WordLevel,
}

impl TokenizerModelKind {
    /// The kind a document's `model.type` names, when it names one.
    ///
    /// The spellings are the ones the format writes, and a name outside them is not guessed at:
    /// an unknown algorithm decides how every token is produced, so saying "some model" would be
    /// an answer that cannot be acted on.
    pub fn of_name(name: &str) -> Option<Self> {
        Some(match name {
            "BPE" => Self::Bpe,
            "Unigram" => Self::Unigram,
            "WordPiece" => Self::WordPiece,
            "WordLevel" => Self::WordLevel,
            _ => return None,
        })
    }

    /// The name the document writes for this kind.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Bpe => "BPE",
            Self::Unigram => "Unigram",
            Self::WordPiece => "WordPiece",
            Self::WordLevel => "WordLevel",
        }
    }

    /// Whether the model applies a merge table.
    ///
    /// Only byte-pair encoding does, so a document whose model is not BPE and which holds merges is
    /// describing something its own algorithm will not use.
    pub const fn uses_merges(self) -> bool {
        matches!(self, Self::Bpe)
    }
}

#[cfg(test)]
mod tests {
    use super::TokenizerModelKind;

    #[test]
    fn the_four_algorithms_round_trip_through_their_names() {
        for kind in [
            TokenizerModelKind::Bpe,
            TokenizerModelKind::Unigram,
            TokenizerModelKind::WordPiece,
            TokenizerModelKind::WordLevel,
        ] {
            assert_eq!(
                TokenizerModelKind::of_name(kind.name()),
                Some(kind),
                "{kind:?}"
            );
        }

        // An algorithm this reader does not know is not guessed at.
        assert_eq!(TokenizerModelKind::of_name("BPE-dropout"), None);
        assert_eq!(TokenizerModelKind::of_name("bpe"), None);
        assert_eq!(TokenizerModelKind::of_name(""), None);
    }

    #[test]
    fn only_byte_pair_encoding_uses_a_merge_table() {
        assert!(TokenizerModelKind::Bpe.uses_merges());
        assert!(!TokenizerModelKind::Unigram.uses_merges());
        assert!(!TokenizerModelKind::WordPiece.uses_merges());
        assert!(!TokenizerModelKind::WordLevel.uses_merges());
    }
}
