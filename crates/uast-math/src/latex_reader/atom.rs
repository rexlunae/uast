//! An item that takes scripts.

use uast_core::NodeId;

/// An item scripts may attach to, and how they attach.
#[derive(Debug, Clone, Copy)]
pub(super) struct Atom {
    pub(super) id: NodeId,
    pub(super) start: usize,
    /// Whether scripts attach as limits under and over it (`\sum`, `\lim`).
    pub(super) limits: bool,
    /// Whether an operand has just been read, so a following `-` is infix.
    pub(super) operand: bool,
}
