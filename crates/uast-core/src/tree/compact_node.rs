use super::{CompactFieldId, CompactKindId, Span};

/// One node of a [`CompactTree`](super::CompactTree), in pre-order.
///
/// `kind` and `field` index the view's [`kinds`](super::CompactTree::kinds)
/// and [`fields`](super::CompactTree::fields) tables. `children` counts the
/// nodes that follow it in pre-order as its direct children, so the view
/// nests without nesting in memory, and a deep tree is walked without
/// recursion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CompactNode {
    pub kind: CompactKindId,
    pub field: Option<CompactFieldId>,
    pub span: Span,
    pub children: u32,
}
