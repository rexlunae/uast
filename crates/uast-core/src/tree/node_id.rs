use serde::{Deserialize, Serialize};

/// A stable identifier of one node inside a `Tree` arena.
///
/// Identifiers are issued by a `TreeBuilder` or by tree operations and
/// remain meaningful for the tree instance that issued them. Revisions
/// return new trees; identifiers into unrevised regions resolve to the
/// same subtrees in the revision (spec 0001, INV-6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct NodeId(u32);

impl NodeId {
    /// Wraps an arena index. Callers outside the crate obtain identifiers
    /// from builders and trees rather than constructing them directly.
    pub const fn new(index: u32) -> Self {
        Self(index)
    }

    /// The arena index this identifier wraps.
    pub const fn index(self) -> u32 {
        self.0
    }

    /// The arena index as a `usize`, for direct indexing.
    pub const fn as_usize(self) -> usize {
        self.0 as usize
    }
}
