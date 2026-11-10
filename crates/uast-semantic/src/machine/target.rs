use super::Value;
use serde::{Deserialize, Serialize};
use uast_core::NodeId;

/// Where control goes.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Target {
    /// A fixed address, as a disassembler prints a direct branch's target.
    Address(u64),
    /// The address an `Address` node names: a label or symbol in assembly text.
    Symbol(NodeId),
    /// An address computed when the instruction runs: an indirect branch or call,
    /// through a register or memory. Control-flow recovery records it unresolved.
    Computed(Value),
}
