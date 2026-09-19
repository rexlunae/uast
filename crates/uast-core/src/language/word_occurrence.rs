use crate::language::LexemeMatch;
use crate::language::writing::CharacterOccurrence;
use serde::{Deserialize, Serialize};

/// A word from the analyzed text together with its lexicon match, if any,
/// and the characters it is written with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WordOccurrence {
    pub word: String,
    pub lexeme: Option<LexemeMatch>,
    pub characters: Vec<CharacterOccurrence>,
}
