use uast_core::{NodeId, Uast};

/// What one production of the notation yields.
///
/// The notation has two kinds of result because the envelope forms (`empty`, a
/// quoted string, `[…]`, `@speaker …`) build a whole [`Uast`], while a
/// parenthesized node builds one arena entry of a [`Tree`](uast_core::Tree)
/// whose root can only be finalized once the outermost node has closed.
pub(crate) enum NotationValue {
    /// A finished envelope value. Boxed because the envelope is much larger
    /// than a node identifier, and the node result is the common case.
    Uast(Box<Uast>),
    /// The outermost spine node, ready to be finalized into a tree.
    Node(NodeId),
}
