use serde::{Deserialize, Serialize};

/// A vertex of a [`PickleGraph`](crate::PickleGraph), by its place in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct VertexId(pub(crate) u32);

impl VertexId {
    /// The vertex's place in its graph.
    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

impl std::fmt::Display for VertexId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "vertex {}", self.0)
    }
}
