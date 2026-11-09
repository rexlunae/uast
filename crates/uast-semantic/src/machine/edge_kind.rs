use serde::{Deserialize, Serialize};

/// How control leaves a basic block along an [`Edge`](super::Edge).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EdgeKind {
    /// The block's control transfer is taken: a jump or return, unconditional or with
    /// its guard true.
    Branch,
    /// Control goes on to the next instruction in program order: the block ends because
    /// another block starts there, or its control transfer is guarded and the guard is
    /// false.
    FallThrough,
}
