//! Whether a polynomial equation holds identically.

use serde::{Deserialize, Serialize};

use crate::Variable;

/// What a polynomial equation says once both sides are expanded: that its
/// sides are the same polynomial, that they never meet, or a condition on
/// its unknowns.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PolynomialIdentity {
    /// The sides are the same polynomial: `(x+1)² = x² + 2x + 1`.
    Holds,
    /// The sides differ by a nonzero constant: `x + 1 = x`.
    Contradiction,
    /// The sides differ by a polynomial in `unknowns` of `degree`, which the
    /// equation says is zero: `x² = 4` is a condition on `x` of degree 2.
    Condition {
        unknowns: Vec<Variable>,
        degree: u32,
    },
}
