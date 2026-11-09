use uast_core::NodeId;

/// An attribute read from a tag, held until every namespace declaration in
/// the tag is known.
pub(crate) struct PendingAttribute {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) name: (usize, usize),
    pub(crate) value: String,
    pub(crate) children: Vec<NodeId>,
}
