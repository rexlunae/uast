use crate::language::{GrammaticalCategory, LanguageTag};
use serde::{Deserialize, Serialize};

/// A lexicon match for a word occurrence: the headword the word belongs to,
/// the language it came from, and the dialect or grammatical category of the
/// matched form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LexemeMatch {
    pub headword: String,
    pub language: LanguageTag,
    pub dialect: Option<LanguageTag>,
    pub category: Option<GrammaticalCategory>,
}
