use super::InstructionSemantics;
use serde::{Deserialize, Serialize};
use uast_core::{ByteOrder, InstructionSet, NodeId};

/// The instructions of one `Program` node, lifted, in program order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiftedProgram {
    /// The `Program` node.
    pub program: NodeId,
    pub isa: InstructionSet,
    /// The order its memory accesses use: the one the tree states, or else the
    /// instruction set's usual one; `None` when neither is known.
    pub byte_order: Option<ByteOrder>,
    pub instructions: Vec<InstructionSemantics>,
}
