mod catalog;
mod discourse_parser;
mod embedder;
mod natural_language_parser;
mod words;

pub use catalog::Catalog;
pub use discourse_parser::DiscourseParser;
pub use embedder::Embedder;
pub use natural_language_parser::NaturalLanguageParser;

// The README's examples are compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme {}
