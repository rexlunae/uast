use crate::language::writing::{Character, ScriptKind, WritingSystem};
use serde::{Deserialize, Serialize};

/// A writing system as used by a language: its typology together with the
/// characters (the alphabet, syllabary, or inventory) recorded for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Script {
    pub system: WritingSystem,
    pub kind: ScriptKind,
    pub characters: Vec<Character>,
}

impl Script {
    /// Finds the character recorded under `text`.
    pub fn character(&self, text: &str) -> Option<&Character> {
        self.characters
            .iter()
            .find(|character| character.text == text)
    }
}
