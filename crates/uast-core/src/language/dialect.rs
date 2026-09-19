use crate::language::LanguageTag;
use serde::{Deserialize, Serialize};

/// A regional or social variety of a language, identified by its name and
/// tag.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dialect {
    pub name: String,
    pub tag: LanguageTag,
    pub region: Option<String>,
}
