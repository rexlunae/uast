use super::writing::{ScriptCode, WritingSystem};
use super::{LanguageScope, LanguageTag};

/// Registry metadata for one human language subtag from the IANA Language
/// Subtag Registry (covering ISO 639-1, ISO 639-2, and ISO 639-3).
///
/// Recording a language here identifies its code, name, scope, macrolanguage,
/// and default/likely script; it does not claim lexicon or translation grammar
/// coverage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LanguageRecord {
    /// Canonical primary BCP 47 subtag (`en`, `ru`, `zh`, `nv`, `tok`).
    pub code: &'static str,
    /// Primary official English name from the IANA registry.
    pub name: &'static str,
    /// Individual language, macrolanguage, collection, or special code.
    pub scope: LanguageScope,
    /// Enclosing macrolanguage primary subtag, if any (e.g., `zh` for `cmn`).
    pub macrolanguage: Option<&'static str>,
    /// Default or likely ISO 15924 script (`Suppress-Script` or CLDR likely
    /// subtags), when established.
    pub default_script: Option<ScriptCode>,
    /// Canonical replacement primary subtag for deprecated codes (`iw` -> `he`).
    pub preferred_value: Option<&'static str>,
    /// Whether this subtag is deprecated in the IANA registry.
    pub deprecated: bool,
}

impl LanguageRecord {
    /// Parses this record's primary subtag as a validated [`LanguageTag`].
    pub fn tag(&self) -> LanguageTag {
        self.code
            .parse()
            .expect("every registry record holds a valid BCP 47 primary subtag")
    }

    /// The default or likely [`WritingSystem`] for this language, when known.
    pub fn writing_system(&self) -> Option<WritingSystem> {
        self.default_script.map(WritingSystem::from_code)
    }

    /// Whether this record names a non-deprecated individual language.
    pub const fn is_active_individual(&self) -> bool {
        !self.deprecated && matches!(self.scope, LanguageScope::Individual)
    }
}
