use serde::{Deserialize, Serialize};

/// The linguistic typology of a writing system.
///
/// A script the vocabularies carry answers its own typology through
/// [`WritingSystem::kind`](crate::WritingSystem::kind), which reads it from the
/// same census row that records the script's ranges.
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
    /// One symbol per syllable, built from symbols that spell its parts, as in
    /// Bopomofo.
    SemiSyllabary,
    /// One symbol per word or morpheme, as in Han.
    Logosyllabary,
    /// Marks compose the sounds they represent, as in Hangul.
    Featural,
}
