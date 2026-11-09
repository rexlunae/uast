use super::RegisterRef;
use serde::{Deserialize, Serialize};

/// What is known of an instruction outside the lifter's tables: the registers it
/// names, any of which it may read or write, and whether it touches memory.
///
/// Lifting never fails on an unknown mnemonic. An opaque instruction is assumed to
/// fall through; data-flow analysis treats each named register as both used and
/// clobbered. A register of an instruction set without a lifting table is given whole,
/// by the name the tree gives it, at the instruction set's word width (0 when the
/// registry records none).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct OpaqueEffect {
    pub registers: Vec<RegisterRef>,
    pub accesses_memory: bool,
}
