//! A child of a converted element.

use uast_core::NodeId;

/// A node built for one child of an element: whether it is structural (a math
/// node or an error) or a token (a tag, a comment, white space), the XML
/// element it was read from, if any, and the bytes it spans.
#[derive(Debug, Clone, Copy)]
pub(super) struct Item {
    pub(super) id: NodeId,
    pub(super) structural: bool,
    pub(super) element: Option<NodeId>,
    pub(super) start: usize,
    pub(super) end: usize,
}
