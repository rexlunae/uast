mod catalog;
mod chunker;
mod discourse_parser;
mod embedder;
mod fusion;
mod language_profile;
mod natural_language_parser;
mod null_subject;
mod realized;
mod realizer;
mod seed;
mod words;

pub use catalog::Catalog;
pub use chunker::Chunker;
pub use discourse_parser::DiscourseParser;
pub use embedder::Embedder;
pub use fusion::Fusion;
pub use language_profile::LanguageProfile;
pub use natural_language_parser::NaturalLanguageParser;
pub use null_subject::NullSubject;
pub use realized::Realized;
pub use realizer::Realizer;

// The README's examples are compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme {}
