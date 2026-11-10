use uast_core::{AttributeValue, NodeId};

/// An element whose start tag has been read and whose end tag has not.
pub(crate) struct OpenElement {
    pub(crate) start: usize,
    pub(crate) name: (usize, usize),
    pub(crate) attributes: Vec<(String, AttributeValue)>,
    pub(crate) children: Vec<NodeId>,
}
