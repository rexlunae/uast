use super::{BlockId, PhiOperand};
use serde::{Deserialize, Serialize};

/// Where a definition happens.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DefinitionSite {
    /// The value the storage holds when the function is entered: an argument, a
    /// register to preserve, or whatever the caller left.
    Entry,
    /// A transfer of this instruction (an index into the lifted program), or a
    /// register an opaque instruction may write.
    Instruction(usize),
    /// What a call at this instruction leaves in a register the calling convention
    /// lets it change: the result register, or garbage.
    Call(usize),
    /// Where control from different definitions meets, at the start of `block`.
    Phi {
        block: BlockId,
        operands: Vec<PhiOperand>,
    },
}
