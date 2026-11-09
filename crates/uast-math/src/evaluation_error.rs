//! Why a formula has no exact value.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::{MathSymbol, Variable};

/// Why a formula has no exact rational value, or no truth value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvaluationError {
    /// A variable with no value.
    Unbound(Variable),
    /// A division, inverse or reciprocal power of zero.
    DivisionByZero,
    /// A value too large for an exact rational of 128-bit parts.
    Overflow,
    /// A value that exists but is not rational (`√2`, `π`, `ln 2`).
    Irrational,
    /// A sum or product over more terms than are evaluated.
    TooManyTerms,
    /// A truth value where a number was needed, or a number where a truth
    /// value was.
    WrongSort,
    /// A symbol, or a form, that exact evaluation does not cover.
    Unsupported(Option<MathSymbol>),
    /// Layout the reader could not give a meaning.
    Unreadable,
}

impl fmt::Display for EvaluationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unbound(variable) => write!(f, "{variable} has no value"),
            Self::DivisionByZero => f.write_str("division by zero"),
            Self::Overflow => f.write_str("the exact value is too large"),
            Self::Irrational => f.write_str("the value is not rational"),
            Self::TooManyTerms => f.write_str("too many terms to evaluate"),
            Self::WrongSort => f.write_str("a truth value and a number confused"),
            Self::Unsupported(Some(symbol)) => write!(f, "{symbol} is not evaluated"),
            Self::Unsupported(None) => f.write_str("this form is not evaluated"),
            Self::Unreadable => f.write_str("part of the formula has no meaning"),
        }
    }
}

impl std::error::Error for EvaluationError {}
