//! One block of a VHDX image: where it is, and whether it is there.

use serde::{Deserialize, Serialize};

use crate::VhdxBlockState;

/// One block of the virtual disk.
///
/// The block allocation table has one eight-byte entry per block: three bits of state and an
/// offset in mebibytes. The state is the question the format answers in more detail than "there
/// or not there" — a block can be absent, undefined, stated to be zero, unmapped, fully present
/// or partially present — and only the last two name bytes in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct VhdxBlock {
    /// Where the block sits in the allocation table.
    pub index: u64,
    /// What the entry says about it.
    pub state: VhdxBlockState,
    /// The block's bytes in the file, when the entry names them.
    pub begin: Option<u64>,
    /// The end of that range.
    pub end: Option<u64>,
}

impl VhdxBlock {
    /// The file range the block occupies, when it is in this file.
    pub fn range(&self) -> Option<(u64, u64)> {
        match (self.begin, self.end) {
            (Some(begin), Some(end)) => Some((begin, end)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::VhdxBlock;
    use crate::VhdxBlockState;

    #[test]
    fn a_block_names_a_range_only_when_the_file_holds_it() {
        let present = VhdxBlock {
            index: 3,
            state: VhdxBlockState::FullyPresent,
            begin: Some(0x80_0000),
            end: Some(0x100_0000),
        };
        assert_eq!(present.range(), Some((0x80_0000, 0x100_0000)));

        // A block that is absent names no range: an empty one would be a claim that it occupies
        // nothing rather than that it is somewhere else.
        let zero = VhdxBlock {
            index: 4,
            state: VhdxBlockState::Zero,
            begin: None,
            end: None,
        };
        assert_eq!(zero.range(), None);
    }
}
