//! A planned node whose children are still being read.

use uast_core::{AttributeValue, CadNode};

/// One open node: its kind, its attributes, and the children read so far,
/// with the extent they cover.
pub(crate) struct PlanFrame {
    pub(crate) kind: CadNode,
    pub(crate) attributes: Vec<(String, AttributeValue)>,
    pub(crate) children: Vec<usize>,
    pub(crate) start: Option<usize>,
    pub(crate) end: usize,
}

impl PlanFrame {
    pub(crate) fn new(kind: CadNode, attributes: Vec<(String, AttributeValue)>) -> Self {
        Self {
            kind,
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
