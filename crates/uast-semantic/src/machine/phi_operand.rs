use super::{BlockId, DefinitionId};
use serde::{Deserialize, Serialize};

/// The definition a phi takes when control arrives from one predecessor.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PhiOperand {
    /// The predecessor block, or `None` for the function's own entry, when the entry
    /// block is also a loop header.
    pub from: Option<BlockId>,
    pub definition: DefinitionId,
}
