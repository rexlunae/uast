//! A child of a converted element.

use uast_core::NodeId;

/// A node built for one child of an element: whether it is structural (a math
/// node or an error) or a token (a tag, a comment, white space), whether it
/// holds an error, and where it starts.
#[derive(Debug, Clone, Copy)]
pub(super) struct Item {
    pub(super) id: NodeId,
    pub(super) structural: bool,
    /// Whether an `Error` was built anywhere in it.
    pub(super) faulty: bool,
    pub(super) start: usize,
}
