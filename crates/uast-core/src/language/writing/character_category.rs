use serde::{Deserialize, Serialize};

/// The role a character plays in its writing system.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CharacterCategory {
    Letter,
    Digit,
    Punctuation,
    Symbol,
    Diacritic,
    /// A character of a syllabary, standing for a whole syllable.
    Syllabogram,
    /// A character standing for a word or morpheme, as in Han.
    Logogram,
    Other(String),
}
