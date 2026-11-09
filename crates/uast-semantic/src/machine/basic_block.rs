use super::{BlockId, Edge};
use serde::{Deserialize, Serialize};
use std::ops::Range;

/// A run of instructions that control enters only at the first and leaves only after
/// the last.
///
/// Calls do not end a block: control comes back to the instruction after the call, and
/// the call is recorded on the [`Function`](super::Function) instead. A guarded
/// instruction that is not a control transfer (an Arm `addeq`) does not end one either.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BasicBlock {
    pub id: BlockId,
    /// Indices into [`LiftedProgram::instructions`](super::LiftedProgram::instructions).
    pub instructions: Range<usize>,
    /// The address of its first instruction, when the tree records one (a tree read
    /// from bytes).
    pub address: Option<u64>,
    /// The instruction whose jump, return or halt ends the block, if one does. With a
    /// delay slot it is the second to last instruction, since the slot runs before the
    /// transfer takes effect.
    pub terminator: Option<usize>,
    /// Where control can go next: nowhere after a halt, or when the program's last
    /// instruction falls off its end. An instruction the lifter does not know is
    /// assumed to fall through, as [`OpaqueEffect`](super::OpaqueEffect) says.
    pub successors: Vec<Edge>,
}
