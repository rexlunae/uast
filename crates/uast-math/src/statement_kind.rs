//! What kind of statement a formula makes.

use serde::{Deserialize, Serialize};

/// What kind of statement a formula makes, read from the top of its meaning.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatementKind {
    /// A term with a value, stating nothing: `x² + 1`.
    Expression,
    /// Two sides said to be equal (or equivalent, congruent, approximately
    /// equal), or a chain of such links: `a = b = c`.
    Equation,
    /// An order or inequation between sides, or a chain with one: `a < b ≤ c`.
    Inequality,
    /// A name defined: `x := 2`.
    Definition,
    /// An element or subset of a set: `x ∈ A`, `A ⊂ B`.
    Membership,
    /// A logical combination or quantification of statements.
    Logical,
    /// Several statements at once: an aligned block of equations.
    System,
}
