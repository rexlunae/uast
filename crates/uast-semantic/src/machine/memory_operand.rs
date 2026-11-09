use super::ShiftKind;
use uast_core::NodeId;

/// A memory reference as the lifter reads it from a `Memory` node and its operand.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct MemoryOperand {
    pub(crate) base: Option<String>,
    pub(crate) index: Option<String>,
    /// The index is subtracted (Arm's `[r1, -r2]`).
    pub(crate) index_negated: bool,
    /// The index's multiplier (`4` in `[rdi + 4*rcx]`).
    pub(crate) scale: u64,
    /// How the index is reshaped first (`sxtw`, `lsl`), and by how much.
    pub(crate) index_shift: Option<(ShiftKind, i64)>,
    pub(crate) displacement: i64,
    /// A symbol added to the address (`[rax*8 + .Ltab]`).
    pub(crate) symbol: Option<NodeId>,
    /// The symbol is a relocation expression (`%lo(sym)($a0)`), not an address.
    pub(crate) relocation: bool,
    /// The access size an operand modifier states (`dword ptr`), in bytes.
    pub(crate) size: Option<u16>,
    /// A term the lifter cannot evaluate (`#offset`, `-r2`): the address is unknown.
    pub(crate) unknown: bool,
    /// A segment override (`fs:`), which the lifter does not model.
    pub(crate) segment: Option<String>,
    /// The base is updated with the address (Arm's `[x0, #8]!`).
    pub(crate) writeback: bool,
    /// The access is at the base, and the base is then updated (Arm's `[x0], #8`).
    pub(crate) post_index: bool,
}
