#[cfg(feature = "apertium")]
mod apertium;
mod case_marking;
mod catalog;
mod chunker;
mod discourse_parser;
mod embedder;
mod fusion;
mod language_profile;
mod morphologies;
mod morphology;
mod natural_language_parser;
mod null_subject;
mod number;
mod number_format;
mod predicate;

mod orthography;

mod realized;
mod realizer;
mod seed;
mod sentence_analysis;
mod translate;
pub mod translation;
mod words;

#[cfg(feature = "apertium")]
pub use apertium::Apertium;
pub use case_marking::{CaseMarker, CaseMarking};
pub use catalog::Catalog;
pub use chunker::{Chunker, ClauseOrder};
pub use discourse_parser::DiscourseParser;
pub use embedder::Embedder;
pub use fusion::Fusion;
pub use language_profile::LanguageProfile;
pub use morphologies::JapaneseMorphology;
pub use morphology::{Morphological, Morphology, Piece, WordUnits};
pub use natural_language_parser::NaturalLanguageParser;
pub use null_subject::NullSubject;
pub use number::{Number, Value};
pub use number_format::NumberFormat;
pub use orthography::{Orthography, Spacing};
pub use predicate::Predicate;
pub use realized::Realized;
pub use realizer::Realizer;
pub use sentence_analysis::SentenceAnalysis;
pub use translate::Translator;

// The README's examples are compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme {}
