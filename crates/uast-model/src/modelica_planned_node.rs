//! A Modelica node planned but not yet in a tree.

use uast_core::{AttributeValue, NodeType, Span};

/// A closed node, waiting to be pushed into the tree.
pub(crate) struct ModelicaPlannedNode {
    pub(crate) node_type: NodeType,
    pub(crate) span: Span,
    pub(crate) attributes: Vec<(String, AttributeValue)>,
    pub(crate) children: Vec<usize>,
}
