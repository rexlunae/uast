//! What reading one atom produced.

use uast_core::NodeId;

use super::Atom;

/// What reading one atom produced.
#[derive(Debug, Clone, Copy)]
pub(super) enum Piece {
    /// Something scripts may attach to.
    Atom(Atom),
    /// A token or an error that takes no scripts; `true` when it is a `Token`.
    Plain(NodeId, bool),
}
