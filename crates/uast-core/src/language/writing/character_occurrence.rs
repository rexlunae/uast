use crate::language::writing::{Character, WritingSystem};
use serde::{Deserialize, Serialize};

/// A character from a word occurrence, classified into its writing system
/// and, when the language records the script, matched against its inventory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CharacterOccurrence {
    pub character: String,
    pub system: Option<WritingSystem>,
    pub matched: Option<Character>,
}
