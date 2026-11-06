//! A position in a squashfs table of metadata blocks.

/// A position in a table of metadata blocks: the block's address in the image, and an offset
/// into that block once it is decompressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Position {
    pub(crate) block: u64,
    pub(crate) offset: usize,
}

impl Position {
    /// The position a metadata reference names, relative to a table's start.
    ///
    /// A reference packs the block's offset from the table start into its upper bits and the
    /// offset within the decompressed block into its low sixteen.
    pub(crate) fn of_reference(table: u64, reference: u64) -> Self {
        Self {
            block: table + (reference >> 16),
            offset: (reference & 0xFFFF) as usize,
        }
    }
}
