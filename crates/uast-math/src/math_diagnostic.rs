//! Something worth knowing about a formula's meaning.

use serde::{Deserialize, Serialize};
use uast_core::NodeId;

use crate::Variable;

/// Something worth knowing about a formula's meaning: a part with no meaning,
/// a closed part that divides by zero, or a variable used in two ways.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MathDiagnostic {
    /// Layout the reader could not give a meaning, and why.
    Unreadable {
        node: Option<NodeId>,
        reason: String,
    },
    /// A closed part whose value divides by zero.
    DivisionByZero { node: Option<NodeId> },
    /// A binder rebinds a variable already bound around it.
    Shadowed { variable: Variable },
    /// A variable is free in one place and bound in another, as `x` in
    /// `∫ x dx + x`.
    FreeAndBound { variable: Variable },
}
