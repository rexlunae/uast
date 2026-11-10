/// One record of an LLVM bitstream as read, before it becomes a node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BitcodeRecord {
    /// The record's code, which with its block names it.
    pub(crate) code: u64,
    /// The bits the code was read from (none, when the abbreviation fixes it).
    pub(crate) code_bits: (usize, usize),
    /// Each operand: its value and the bits it was read from.
    pub(crate) values: Vec<(u64, usize, usize)>,
    /// The bytes of the record's blob, if it has one.
    pub(crate) blob: Option<(usize, usize)>,
}
