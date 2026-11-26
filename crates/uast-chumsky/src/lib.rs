mod chumsky_parser;
mod notation_value;

pub use chumsky_parser::ChumskyParser;

// The README's examples are compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme {}
