use serde::{Deserialize, Serialize};

/// The linguistic typology of a writing system.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScriptKind {
    /// One symbol per phoneme, as in Latin or Cyrillic.
    Alphabet,
    /// One symbol per consonant, with vowels left implicit or marked
    /// secondarily, as in Arabic or Hebrew.
    Abjad,
    /// One symbol per consonant-vowel unit, with vowels marked as
    /// modifications, as in Devanagari.
    Abugida,
    /// One symbol per syllable, as in Hiragana or Cherokee.
    Syllabary,
    /// One symbol per word or morpheme, as in Han.
    Logosyllabary,
    /// Marks compose the sounds they represent, as in Hangul.
    Featural,
}
