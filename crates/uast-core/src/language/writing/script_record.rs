use super::{ScriptCode, ScriptKind, WritingSystem};

/// Metadata for one ISO 15924 script registered in the IANA Language Subtag
/// Registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ScriptRecord {
    /// Canonical four-letter ISO 15924 code (`Latn`, `Cyrl`, `Arab`, `Kawi`).
    pub code: ScriptCode,
    /// Official English description from the IANA registry.
    pub name: &'static str,
}

impl ScriptRecord {
    /// The [`WritingSystem`] corresponding to this script's ISO 15924 code.
    pub fn writing_system(&self) -> WritingSystem {
        WritingSystem::from_code(self.code)
    }

    /// Structural kind of this script (alphabet, abjad, abugida, syllabary,
    /// logosyllabary), when classified by [`WritingSystem::kind`].
    pub fn kind(&self) -> Option<ScriptKind> {
        self.writing_system().kind()
    }
}
