//! One way a `tokenizer.json` and a GGUF container's tokenizer disagree.

use std::fmt;

use serde::{Deserialize, Serialize};
use uast_gguf::GgufTokenType;

use crate::TokenizerModelKind;

/// One fact that `tokenizer.json` and the `tokenizer.ggml.*` keys state differently.
///
/// Every checkpoint ships its tokenizer twice, and the two are one fact. A difference says *where*
/// they part — the id, the rank, the key — because "the vocabularies differ" cannot be acted on
/// and "id 220 is `▁the` in one and `▁tha` in the other" can.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TokenizerDifference {
    /// The container states no vocabulary at all: `tokenizer.ggml.tokens` is absent or not an
    /// array of strings.
    NoVocabulary,
    /// The two name different algorithms, or the container names none.
    ///
    /// The same vocabulary under a different algorithm segments text differently, so the strings
    /// agreeing says nothing until the algorithms do. The container's name is kept as it is written,
    /// since the set of names converters write is open; a name this check does not know is not a
    /// difference, because it cannot say which algorithm the name means.
    Model {
        json: TokenizerModelKind,
        gguf: Option<String>,
    },
    /// The two address different numbers of tokens.
    ///
    /// The container's count leaves out a trailing run of unused entries, which is how a converter
    /// pads a vocabulary out to the width of the embedding table; padding is not a token.
    VocabularySize { json: usize, gguf: usize },
    /// One id addresses a different token in each, or a token in only one of them.
    Token {
        id: u32,
        json: Option<String>,
        gguf: Option<String>,
    },
    /// A token is special in one and not in the other: the document calls it special and the
    /// container types it as an ordinary or unused piece, or the document does not and the container
    /// types it as a control token.
    ///
    /// Special is a claim about the model — the token is never produced by splitting text — and a
    /// container that types it as normal will let text spell it.
    Special {
        id: u32,
        content: String,
        /// Whether the document calls the token special.
        json: bool,
        gguf: GgufTokenType,
    },
    /// A Unigram piece is scored differently in each, in millionths; the scores rank the ways a
    /// text can be split, so a different score can choose a different split.
    Score { id: u32, json: i64, gguf: i64 },
    /// The document's model uses a merge table and the container states none, or the reverse.
    MergesAbsent { json: bool, gguf: bool },
    /// The two merge tables have different lengths.
    MergeCount { json: usize, gguf: usize },
    /// One rank holds a different pair in each.
    Merge {
        rank: usize,
        json: Option<String>,
        gguf: Option<String>,
    },
}

impl fmt::Display for TokenizerDifference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoVocabulary => f.write_str("the container states no vocabulary"),
            Self::VocabularySize { json, gguf } => write!(
                f,
                "the document addresses {json} tokens and the container {gguf}"
            ),
            Self::Token { id, json, gguf } => {
                write!(
                    f,
                    "id {id} is {json:?} in the document and {gguf:?} in the container"
                )
            }
            Self::Model { json, gguf } => match gguf {
                Some(gguf) => write!(
                    f,
                    "the document's model is {} and the container's is {gguf:?}",
                    json.name()
                ),
                None => write!(
                    f,
                    "the document's model is {} and the container names none",
                    json.name()
                ),
            },
            Self::Special {
                id,
                content,
                json,
                gguf,
            } => write!(
                f,
                "id {id} ({content:?}) is {} in the document and {gguf} in the container",
                if *json { "special" } else { "ordinary" }
            ),
            Self::Score { id, json, gguf } => write!(
                f,
                "id {id} scores {json} millionths in the document and {gguf} in the container"
            ),
            Self::MergesAbsent { json, gguf } => write!(
                f,
                "the document {} a merge table and the container {}",
                if *json { "uses" } else { "has no use for" },
                if *gguf { "states one" } else { "states none" }
            ),
            Self::MergeCount { json, gguf } => write!(
                f,
                "the document ranks {json} merges and the container {gguf}"
            ),
            Self::Merge { rank, json, gguf } => write!(
                f,
                "rank {rank} is {json:?} in the document and {gguf:?} in the container"
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::TokenizerDifference;

    #[test]
    fn a_difference_names_where_the_two_part() {
        let edited = TokenizerDifference::Token {
            id: 220,
            json: Some("\u{2581}the".to_string()),
            gguf: Some("\u{2581}tha".to_string()),
        };

        assert_eq!(
            edited.to_string(),
            "id 220 is Some(\"\u{2581}the\") in the document and Some(\"\u{2581}tha\") in the container"
        );
    }
}
