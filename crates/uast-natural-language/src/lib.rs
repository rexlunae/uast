mod catalog;
mod discourse_parser;
mod embedder;
mod language_profile;
mod natural_language_parser;
mod realized;
mod realizer;
mod words;

pub use catalog::Catalog;
pub use discourse_parser::DiscourseParser;
pub use embedder::Embedder;
pub use language_profile::LanguageProfile;
pub use natural_language_parser::NaturalLanguageParser;
pub use realized::Realized;
pub use realizer::Realizer;

// The README's examples are compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme {}
