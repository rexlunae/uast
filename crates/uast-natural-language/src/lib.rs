mod article_system;
mod case_marking;
mod catalog;
mod chunker;
mod closed_class;
mod company_part;
mod discourse_parser;
mod embedder;
mod fusion;
mod grading;
mod language_profile;
mod language_resources;
mod letter_profile;
mod morphologies;
mod morphology;
mod natural_language_parser;
mod null_subject;
mod number;
mod number_format;
mod orthography;
mod pack;
mod predicate;

mod realization_assumption;
mod realized;
mod realizer;
mod seed;
mod sentence_analysis;
mod text_form;
mod translate;
pub mod translation;
mod words;

pub use article_system::ArticleSystem;
pub use case_marking::{CaseMarker, CaseMarking};
pub use catalog::Catalog;
pub use chunker::{Chunker, ClauseOrder};
pub use discourse_parser::DiscourseParser;
pub use embedder::Embedder;
pub use fusion::Fusion;
pub use language_profile::LanguageProfile;
pub use language_resources::LanguageResources;
pub use morphologies::{
    AffixMorphology, AffixRule, JapaneseMorphology, KoreanMorphology, LexiconMorphology,
};
pub use morphology::{Morphological, Morphology, Piece, WordUnits};
pub use natural_language_parser::NaturalLanguageParser;
pub use null_subject::NullSubject;
pub use number::{Number, Value};
pub use number_format::NumberFormat;
pub use orthography::{Orthography, Spacing};
pub use pack::{LanguagePack, PackMetadata, PackStore};
pub use predicate::Predicate;
pub use realization_assumption::RealizationAssumption;
pub use realized::Realized;
pub use realizer::Realizer;
pub use sentence_analysis::SentenceAnalysis;
pub use text_form::{TextForm, UnknownTextForm};
pub use translate::Translator;

/// Whether a verb in `lang_base` governs a dative (`Case=Dat`) direct `Obj`
/// instead of an accusative direct object.
///
/// Valency is per-language: Russian and German both govern dative on
/// `uast:help` (`помогать`/`helfen`) and `uast:believe` (`верить`/`glauben`),
/// whereas German also governs dative on `uast:thank` (`danken`) and
/// `uast:forgive` (`verzeihen`) where Russian governs accusative
/// (`благодарить`, `прощать`).
pub(crate) fn governs_dative_object(
    lang_base: &str,
    concept: Option<&uast_core::ConceptId>,
    lemma: Option<&str>,
) -> bool {
    match lang_base {
        "ru" => {
            concept.is_some_and(|c| matches!(c.as_str(), "uast:help" | "uast:believe"))
                || matches!(lemma, Some("помогать" | "верить"))
        }
        "de" => {
            concept.is_some_and(|c| {
                matches!(
                    c.as_str(),
                    "uast:help" | "uast:believe" | "uast:thank" | "uast:forgive"
                )
            }) || matches!(lemma, Some("helfen" | "glauben" | "danken" | "verzeihen"))
        }
        _ => false,
    }
}

/// Whether a verb in `lang_base` governs a genitive (`Case=Gen`) direct `Obj`
/// instead of an accusative direct object.
pub(crate) fn governs_genitive_object(
    lang_base: &str,
    concept: Option<&uast_core::ConceptId>,
    lemma: Option<&str>,
) -> bool {
    match lang_base {
        "ru" => {
            concept.is_some_and(|c| {
                matches!(
                    c.as_str(),
                    "uast:fear" | "uast:avoid" | "uast:reach" | "uast:deserve"
                )
            }) || matches!(
                lemma,
                Some("бояться" | "избегать" | "достигать" | "заслуживать")
            )
        }
        _ => false,
    }
}

/// Whether a verb in `lang_base` governs an instrumental (`Case=Ins`) direct
/// `Obj` instead of an accusative direct object.
pub(crate) fn governs_instrumental_object(
    lang_base: &str,
    concept: Option<&uast_core::ConceptId>,
    lemma: Option<&str>,
) -> bool {
    match lang_base {
        "ru" => {
            concept.is_some_and(|c| matches!(c.as_str(), "uast:manage" | "uast:own" | "uast:rule"))
                || matches!(lemma, Some("управлять" | "владеть" | "править"))
        }
        _ => false,
    }
}

// The README's examples are compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme {}
