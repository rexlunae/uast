//! A planned Modelica node whose children are still being read.

use uast_core::{AttributeValue, NodeType};

/// One open node: its type, its attributes, and the children read so far,
/// with the extent they cover.
pub(crate) struct ModelicaPlanFrame {
    pub(crate) node_type: NodeType,
    pub(crate) attributes: Vec<(String, AttributeValue)>,
    pub(crate) children: Vec<usize>,
    pub(crate) start: Option<usize>,
    pub(crate) end: usize,
}

impl ModelicaPlanFrame {
    pub(crate) fn new(node_type: NodeType, attributes: Vec<(String, AttributeValue)>) -> Self {
        Self {
            node_type,
            attributes,
            children: Vec::new(),
            start: None,
            end: 0,
        }
    }

    /// Adds a child that covers `start..end`.
    pub(crate) fn add(&mut self, index: usize, start: usize, end: usize) {
        self.children.push(index);
        self.start.get_or_insert(start);
        self.end = self.end.max(end);
    }
}
