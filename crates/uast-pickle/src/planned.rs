use uast_core::{AttributeValue, NodeType};

/// One node of the tree [`PickleGraph::into_tree`] plans before it pushes.
pub(crate) struct Planned {
    pub(crate) node_type: NodeType,
    pub(crate) attributes: Vec<(String, AttributeValue)>,
    pub(crate) children: Vec<usize>,
    /// For a `Ref`, the planned node it names.
    pub(crate) target: Option<usize>,
}
