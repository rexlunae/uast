use crate::language::LanguageTag;
use serde::{Deserialize, Serialize};

/// A spelling of a word, optionally tied to the dialect that uses it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spelling {
    pub form: String,
    pub dialect: Option<LanguageTag>,
}
