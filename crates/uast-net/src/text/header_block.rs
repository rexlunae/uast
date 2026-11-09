use uast_core::NodeId;

/// Header fields as read: their nodes (and the blank line's tokens), their
/// names and values in order, and where the bytes after the blank line begin.
pub(crate) struct HeaderBlock {
    /// The `HeaderField` nodes, then the blank line's tokens.
    pub(crate) nodes: Vec<NodeId>,
    /// Each field's name and unfolded value.
    pub(crate) fields: Vec<(String, String)>,
    /// The offset after the blank line.
    pub(crate) end: usize,
}
