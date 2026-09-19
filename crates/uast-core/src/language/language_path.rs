use crate::language::{Dialect, Language, LanguageFamily};
use serde::{Deserialize, Serialize};

/// The chain parsed down from a language family into a specific language and,
/// when the text identifies one, its dialect.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguagePath {
    pub family: LanguageFamily,
    pub language: Language,
    pub dialect: Option<Dialect>,
}
