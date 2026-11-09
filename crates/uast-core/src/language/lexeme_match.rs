use crate::language::{Feature, LanguageTag};
use serde::{Deserialize, Serialize};

/// A lexicon match for a word occurrence: the headword the word belongs to,
/// the language it came from, and the dialect and features of the matched
/// form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LexemeMatch {
    pub headword: String,
    pub language: LanguageTag,
    pub dialect: Option<LanguageTag>,
    /// The matched inflection's features; empty for a headword or spelling.
    pub features: Vec<Feature>,
}
