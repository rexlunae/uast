//! The forms a formula's meaning takes.

use serde::{Deserialize, Serialize};
use uast_core::Rational;

use crate::{MathExpression, MathSymbol, Variable};

/// The forms of a meaning, after OpenMath: a number, a variable, a symbol, an
/// application of a head to arguments, or a binding of variables over a body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MathExpressionKind {
    /// An exact number. A decimal numeral is the rational it writes (`0.5` is ½).
    Number(Rational),
    /// A variable.
    Variable(Variable),
    /// A symbol with a fixed meaning: an operator, a constant, a set, a function.
    Symbol(MathSymbol),
    /// A head applied to arguments: `plus(a, b)`, `sin(x)`, `f(x, y)`.
    Apply {
        head: Box<MathExpression>,
        arguments: Vec<MathExpression>,
    },
    /// Variables bound over a body: `forall[x](…)`, `lambda[i](…)`, `exists[δ](…)`.
    Bind {
        binder: MathSymbol,
        variables: Vec<Variable>,
        body: Box<MathExpression>,
    },
    /// Prose inside a formula that is not a connective.
    Text(String),
    /// Layout that has no meaning the reader could find, and why.
    Error(String),
}
