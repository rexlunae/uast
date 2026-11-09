//! The readings a piece of notation can have.

use serde::{Deserialize, Serialize};

/// One way to read a piece of notation that has more than one: `f(x)` is an
/// application or a product, `x⁻¹` a power or an inverse, `(a, b)` a pair or
/// an interval.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reading {
    /// A function applied to its arguments.
    Application,
    /// A product of juxtaposed factors.
    Multiplication,
    /// A power.
    Power,
    /// The inverse of a function.
    Inverse,
    /// A transpose.
    Transpose,
    /// An ordered pair or tuple.
    Tuple,
    /// An interval of the real line.
    Interval,
    /// An absolute value.
    AbsoluteValue,
    /// The number of elements of a set.
    Cardinality,
    /// The imaginary unit, `√−1`.
    ImaginaryUnit,
    /// Euler's number, `e`.
    EulersNumber,
    /// A variable.
    Variable,
}
