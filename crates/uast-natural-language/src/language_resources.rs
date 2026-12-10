use uast_core::LanguageTag;

use crate::{Catalog, LanguageProfile};

/// Caller-provided data needed to read or realize one language.
#[derive(Debug, Clone, Copy)]
pub struct LanguageResources<'a> {
    /// The language or dialect tag the data describes.
    pub language: &'a LanguageTag,
    /// Lexical entries and language records for this language.
    pub catalog: &'a Catalog,
    /// Grammatical rules used to read or realize this language.
    pub profile: &'a LanguageProfile,
}
