mod json_error;
mod json_parser;
mod json_reader;

pub use json_error::JsonError;
pub use json_parser::JsonParser;

// The README's examples are compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme {}
