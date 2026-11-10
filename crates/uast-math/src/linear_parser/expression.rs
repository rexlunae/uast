//! A parsed expression.

use uast_core::NodeId;

/// A parsed expression and whether scripts on it go under and over.
#[derive(Debug, Clone, Copy)]
pub(super) struct Expression {
    pub(super) id: NodeId,
    pub(super) start: usize,
    pub(super) limits: bool,
}
