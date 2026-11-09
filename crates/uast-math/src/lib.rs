//! Mathematical notation in the UAST.
//!
//! Formulas are read into the `math` dialect ([`uast_core::MathNode`]): one
//! lossless layout tree whatever notation wrote the formula, with the
//! notation named by the root's `language`. The readers share an
//! [`OperatorDictionary`] that says what each operator character is.

mod asciimath_reader;
mod latex_reader;
mod latex_symbol;
mod layout_builder;
mod lexeme;
mod lexeme_kind;
mod linear_notation;
mod linear_parser;
mod operator_dictionary;
mod symbol_role;
mod unicode_math_reader;

pub use asciimath_reader::AsciiMathReader;
pub use latex_reader::LatexReader;
pub use latex_symbol::LatexSymbol;
pub use operator_dictionary::OperatorDictionary;
pub use symbol_role::SymbolRole;
pub use unicode_math_reader::UnicodeMathReader;

use lexeme::Lexeme;
use lexeme_kind::LexemeKind;
use linear_notation::LinearNotation;

#[cfg(test)]
mod latex_reader_tests;
#[cfg(test)]
mod layout_outline;
#[cfg(test)]
mod linear_reader_tests;
