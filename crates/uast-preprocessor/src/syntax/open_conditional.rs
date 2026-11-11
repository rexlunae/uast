use uast_core::NodeId;

/// A conditional being read: its finished branches, the directive that
/// opened the branch being read, and that branch's items so far.
pub(super) struct OpenConditional {
    pub(super) branches: Vec<NodeId>,
    pub(super) head: NodeId,
    pub(super) items: Vec<NodeId>,
}
