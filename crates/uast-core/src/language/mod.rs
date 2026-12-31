mod concept_id;
mod dialect;
mod fit_terms;
mod glottocode;
mod graded_language_id;
mod grammar;
mod grammar_name;
mod grammar_version;
mod grammatical_category;
mod hypothesis_rationale;
mod inflection;
// The main type lives in a file beside its siblings, so the module name matches
// its parent by design (`archive/archive.rs` beside `archive/acl_entry.rs`).
#[allow(clippy::module_inception)]
mod language;
mod language_error;
mod language_family;
mod language_family_wire;
mod language_fit;
mod language_hypothesis;
mod language_path;
mod language_record;
mod language_registry;
mod language_registry_data;
mod language_scope;
mod language_tag;
mod legacy_category;
mod lexeme;
mod lexeme_match;
mod natural_language_analysis;
mod protocol;
mod registry_supplement;
mod source_language;
mod spelling;
mod syntax;
mod word_occurrence;
mod writing;

pub use concept_id::ConceptId;
pub use dialect::Dialect;
pub use fit_terms::FitTerms;
pub use glottocode::Glottocode;
pub use graded_language_id::GradedLanguageId;
pub use grammar::Grammar;
pub use grammar_name::GrammarName;
pub use grammar_version::GrammarVersion;
pub use grammatical_category::GrammaticalCategory;
pub use hypothesis_rationale::HypothesisRationale;
pub use inflection::Inflection;
pub use language::Language;
pub use language_error::LanguageError;
pub use language_family::LanguageFamily;
pub use language_fit::LanguageFit;
pub use language_hypothesis::LanguageHypothesis;
pub use language_path::LanguagePath;
pub use language_record::LanguageRecord;
pub use language_registry::LanguageRegistry;
pub use language_scope::LanguageScope;
pub use language_tag::LanguageTag;
pub(crate) use legacy_category::LegacyCategory;
pub use lexeme::{Lexeme, Valency};
pub use lexeme_match::LexemeMatch;
pub use natural_language_analysis::NaturalLanguageAnalysis;
pub use protocol::{
    ByteOrderRule, Protocol, ProtocolLayer, ProtocolRevision, ProtocolStatus, WireEncoding,
};
pub use source_language::SourceLanguage;
pub use spelling::Spelling;
pub use syntax::{
    Agreement, DependencyAnalysis, DependencyRelation, Feature, FeatureName, FeatureValue,
    Linearization, Loss, Morpheme, MorphemeKind, MultiwordToken, RelationSubtype, Rule, Side,
    SuffixRule, SyntacticWord, Translation, UPos, UniversalRelation, inflect, inflect_as,
};
pub use word_occurrence::WordOccurrence;
pub use writing::{
    Character, CharacterCategory, CharacterOccurrence, Component, ComponentRole, Script,
    ScriptCode, ScriptKind, ScriptRecord, WritingSystem,
};
