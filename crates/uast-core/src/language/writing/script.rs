use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

use crate::language::writing::{Character, ScriptKind, WritingSystem};

/// A writing system as used by a language: its typology together with the
/// characters (the alphabet, syllabary, or inventory) recorded for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Script {
    pub system: WritingSystem,
    pub kind: ScriptKind,
    pub characters: Vec<Character>,
}

impl Script {
    /// Finds the character recorded under `text`, comparing canonical
    /// normalization (NFC) forms so composed and decomposed spellings of the
    /// same character both match the inventory.
    pub fn character(&self, text: &str) -> Option<&Character> {
        let wanted = text.nfc().collect::<String>();

        self.characters
            .iter()
            .find(|character| character.text.nfc().collect::<String>() == wanted)
    }
}

#[cfg(test)]
mod tests {
    use super::Script;
    use crate::language::writing::{Character, CharacterCategory, ScriptKind, WritingSystem};

    #[test]
    fn character_lookups_match_across_normalization_forms() {
        let script = Script {
            system: WritingSystem::Latin,
            kind: ScriptKind::Alphabet,
            characters: vec![Character {
                text: "ñ".to_string(),
                name: Some("eñe".to_string()),
                category: CharacterCategory::Letter,
                components: Vec::new(),
            }],
        };

        assert!(script.character("ñ").is_some());
        assert!(script.character("n\u{0303}").is_some());
        assert!(script.character("x").is_none());
    }
}
