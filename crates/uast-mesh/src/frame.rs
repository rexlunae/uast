//! A node whose children are still being read.

use uast_core::{AttributeValue, MeshNode, NodeId};

/// One open node: its kind, its attributes, and the children read so far,
/// with the extent they cover.
pub(crate) struct Frame {
    pub(crate) kind: MeshNode,
    pub(crate) attributes: Vec<(String, AttributeValue)>,
    pub(crate) children: Vec<NodeId>,
    pub(crate) start: Option<usize>,
    pub(crate) end: usize,
}

impl Frame {
    pub(crate) fn new(kind: MeshNode, attributes: Vec<(String, AttributeValue)>) -> Self {
        Self {
            kind,
            attributes,
            children: Vec::new(),
            start: None,
            end: 0,
        }
    }

    /// Adds a child that covers `start..end`.
    pub(crate) fn add(&mut self, id: NodeId, start: usize, end: usize) {
        self.children.push(id);
        self.start.get_or_insert(start);
        self.end = self.end.max(end);
    }
}
