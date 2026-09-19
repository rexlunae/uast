use serde::{Deserialize, Serialize};

/// The grammatical role of an inflected form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum GrammaticalCategory {
    Plural,
    Genitive,
    PastTense,
    PresentParticiple,
    PastParticiple,
    Comparative,
    Superlative,
    Other(String),
}
