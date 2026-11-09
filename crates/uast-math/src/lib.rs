//! Mathematical notation in the UAST.
//!
//! Formulas are read into the `math` dialect ([`uast_core::MathNode`]): one
//! lossless layout tree whatever notation wrote the formula, with the
//! notation named by the root's `language`. The readers share an
//! [`OperatorDictionary`] that says what each operator character is.
//!
//! A layout tree's meaning is an [`Interpretation`]: a [`MathExpression`] in
//! the shape of OpenMath (numbers, variables, symbols from content
//! dictionaries, applications and bindings), and every [`Ambiguity`] met on
//! the way, such as whether `a(b+c)` applies `a` or multiplies by it. The
//! [`Conventions`] of a text settle the choices a formula alone cannot.

mod ambiguity;
mod asciimath_reader;
mod conventions;
mod interpretation;
mod interpreter;
mod latex_reader;
mod latex_symbol;
mod layout_builder;
mod lexeme;
mod lexeme_kind;
mod linear_notation;
mod linear_parser;
mod math_expression;
mod math_expression_kind;
mod math_symbol;
mod mathml_entity;
mod mathml_reader;
mod operator_dictionary;
mod reading;
mod symbol_role;
mod unicode_math_reader;
mod variable;

pub use ambiguity::Ambiguity;
pub use asciimath_reader::AsciiMathReader;
pub use conventions::Conventions;
pub use interpretation::Interpretation;
pub use latex_reader::LatexReader;
pub use latex_symbol::LatexSymbol;
pub use math_expression::MathExpression;
pub use math_expression_kind::MathExpressionKind;
pub use math_symbol::MathSymbol;
pub use mathml_reader::MathmlReader;
pub use operator_dictionary::OperatorDictionary;
pub use reading::Reading;
pub use symbol_role::SymbolRole;
pub use unicode_math_reader::UnicodeMathReader;
pub use variable::Variable;

use lexeme::Lexeme;
use lexeme_kind::LexemeKind;
use linear_notation::LinearNotation;

#[cfg(test)]
mod interpretation_tests;
#[cfg(test)]
mod latex_reader_tests;
#[cfg(test)]
mod layout_outline;
#[cfg(test)]
mod linear_reader_tests;
#[cfg(test)]
mod mathml_reader_tests;
