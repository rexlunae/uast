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
//!
//! A meaning can then be analysed: [`FormulaAnalysis`] says what kind of
//! statement a formula makes, which variables it leaves free and which it
//! binds, its exact value or truth when it is closed, and whether a
//! polynomial equation holds identically. [`Evaluator`] evaluates over the
//! rationals with values given to variables, and [`Polynomial`] is the
//! normal form that decides identities.

mod ambiguity;
mod asciimath_reader;
mod binding;
mod content_dictionary;
mod content_mathml_reader;
mod content_mathml_writer;
mod conventions;
mod evaluation_error;
mod evaluator;
mod formula_analysis;
mod formula_embedder;
mod interpretation;
mod interpreter;
mod latex_reader;
mod latex_symbol;
mod layout_builder;
mod lexeme;
mod lexeme_kind;
mod linear_notation;
mod linear_parser;
mod math_diagnostic;
mod math_expression;
mod math_expression_kind;
mod math_symbol;
mod mathml_entity;
mod mathml_reader;
mod monomial;
mod openmath_reader;
mod openmath_writer;
mod operator_dictionary;
mod polynomial;
mod polynomial_identity;
mod pragmatic_content;
mod reading;
mod statement_kind;
mod symbol_role;
mod unicode_math_reader;
mod variable;
mod variant_annotation;
mod xml_meaning;
mod xml_text;

pub use ambiguity::Ambiguity;
pub use asciimath_reader::AsciiMathReader;
pub use binding::Binding;
pub use content_dictionary::ContentDictionary;
pub use content_mathml_reader::ContentMathmlReader;
pub use content_mathml_writer::ContentMathmlWriter;
pub use conventions::Conventions;
pub use evaluation_error::EvaluationError;
pub use evaluator::Evaluator;
pub use formula_analysis::FormulaAnalysis;
pub use formula_embedder::FormulaEmbedder;
pub use interpretation::Interpretation;
pub use latex_reader::LatexReader;
pub use latex_symbol::LatexSymbol;
pub use math_diagnostic::MathDiagnostic;
pub use math_expression::MathExpression;
pub use math_expression_kind::MathExpressionKind;
pub use math_symbol::MathSymbol;
pub use mathml_reader::MathmlReader;
pub use monomial::Monomial;
pub use openmath_reader::OpenMathReader;
pub use openmath_writer::OpenMathWriter;
pub use operator_dictionary::OperatorDictionary;
pub use polynomial::Polynomial;
pub use polynomial_identity::PolynomialIdentity;
pub use reading::Reading;
pub use statement_kind::StatementKind;
pub use symbol_role::SymbolRole;
pub use unicode_math_reader::UnicodeMathReader;
pub use variable::Variable;

use lexeme::Lexeme;
use lexeme_kind::LexemeKind;
use linear_notation::LinearNotation;

#[cfg(test)]
mod analysis_tests;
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
#[cfg(test)]
mod pragmatic_content_tests;
#[cfg(test)]
mod prose_tests;
#[cfg(test)]
mod writer_tests;

// The README's examples are compiled and run as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme {}
