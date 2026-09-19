use crate::language::{GrammaticalCategory, LanguageTag};
use serde::{Deserialize, Serialize};

/// An inflected form of a word, optionally tied to the dialect that uses it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Inflection {
    pub form: String,
    pub category: GrammaticalCategory,
    pub dialect: Option<LanguageTag>,
}
