use uast_core::{AttributeValue, PickleNode};

use crate::VertexId;

/// One object of a [`PickleGraph`](crate::PickleGraph), or one part of how
/// an object is made (an `Entry`, a fill, `Keywords`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vertex {
    pub kind: PickleNode,
    pub attributes: Vec<(String, AttributeValue)>,
    /// The vertices it holds. A vertex held by two others is one shared
    /// object, and the tree states it once and refers to it after that.
    pub children: Vec<VertexId>,
}

impl Vertex {
    /// The attribute `key`, when the vertex has it.
    pub fn attribute(&self, key: &str) -> Option<&AttributeValue> {
        self.attributes
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, value)| value)
    }

    /// Whether a second use of this vertex is a copy of it rather than a
    /// reference: plain values have no identity a program can see (CPython
    /// never memoizes them), and neither does the empty tuple.
    pub fn is_plain(&self) -> bool {
        match self.kind {
            PickleNode::None | PickleNode::Bool | PickleNode::Int | PickleNode::Float => true,
            PickleNode::Tuple => self.children.is_empty(),
            _ => false,
        }
    }
}
