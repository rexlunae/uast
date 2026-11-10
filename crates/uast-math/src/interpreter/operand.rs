//! An operand term.

use uast_core::NodeId;

use crate::MathExpression;

/// An operand term.
#[derive(Debug, Clone)]
pub(super) struct Operand {
    pub(super) expression: MathExpression,
    pub(super) node: NodeId,
    /// The elements of a parenthesized group, which can be arguments.
    pub(super) arguments: Option<Vec<MathExpression>>,
}
