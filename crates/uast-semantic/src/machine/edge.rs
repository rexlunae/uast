use super::{Destination, EdgeKind};
use serde::{Deserialize, Serialize};

/// One way control leaves a basic block.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Edge {
    pub kind: EdgeKind,
    pub destination: Destination,
}
