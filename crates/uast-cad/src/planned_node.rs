//! A node whose place in the tree is fixed but which can still gain attributes.

use uast_core::{AttributeValue, NodeType, Span};

/// One node in the order it will be pushed: its id is its index, so a node
/// can name one that is pushed later, which a STEP reference to a later
/// instance needs.
pub(crate) struct PlannedNode {
    pub(crate) node_type: NodeType,
    pub(crate) span: Span,
    pub(crate) attributes: Vec<(String, AttributeValue)>,
    pub(crate) children: Vec<usize>,
}
