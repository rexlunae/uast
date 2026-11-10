use super::Behaviour;
use serde::{Deserialize, Serialize};
use uast_core::NodeId;

/// The meaning of one `Instruction` node of a machine-code tree.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct InstructionSemantics {
    /// The `Instruction` node.
    pub instruction: NodeId,
    pub behaviour: Behaviour,
}
