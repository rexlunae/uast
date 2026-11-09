use serde::{Deserialize, Serialize};
use std::fmt;

/// A basic block of a [`ControlFlowGraph`](super::ControlFlowGraph): its index in
/// [`blocks`](super::ControlFlowGraph::blocks), which run in program order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct BlockId(pub usize);

impl fmt::Display for BlockId {
    /// `b3`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "b{}", self.0)
    }
}
