use super::SlotKind;
use serde::{Deserialize, Serialize};

/// A stack slot a function reads or writes, at a fixed offset from the stack
/// pointer's value on entry.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct StackSlot {
    /// Bytes from the entry stack pointer: below it (negative) the function's own
    /// frame, above it what the caller left.
    pub offset: i64,
    /// The widest access to it.
    pub bytes: u16,
    pub kind: SlotKind,
}
