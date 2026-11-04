//! One block of a VHD image: where it is, and whether it is there.

use serde::{Deserialize, Serialize};

use crate::VhdBlockState;

/// One block of the virtual disk.
///
/// A block is the unit the allocation table addresses, and its state is the question the
/// table and the block's own bitmap answer together: the table says whether the block is
/// in the file, and the bitmap says which of its 512-byte sectors hold data. A block can
/// therefore be *in* the file and still hold nothing, which is a different fact from not
/// being there at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct VhdBlock {
    /// Where the block sits in the allocation table.
    pub index: u32,
    /// Whether this file holds it, and if not, what does.
    pub state: VhdBlockState,
    /// The block's bytes in the file, when it is in the file at all.
    pub begin: Option<u64>,
    /// The end of that range.
    pub end: Option<u64>,
    /// How many of the block's sectors the bitmap marks as stored.
    pub stored_sectors: Option<u64>,
}

impl VhdBlock {
    /// The file range the block occupies, when it is in this file.
    pub fn range(&self) -> Option<(u64, u64)> {
        match (self.begin, self.end) {
            (Some(begin), Some(end)) => Some((begin, end)),
            _ => None,
        }
    }

    /// How many sectors the block covers at all.
    pub fn sectors(&self, block_bytes: u64) -> u64 {
        block_bytes / 512
    }

    /// Whether every sector the block covers is stored.
    pub fn is_full(&self, block_bytes: u64) -> bool {
        self.stored_sectors == Some(self.sectors(block_bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::VhdBlock;
    use crate::VhdBlockState;

    const BLOCK: u64 = 4096;

    #[test]
    fn a_block_says_where_it_is_and_how_much_of_it_is_there() {
        let half = VhdBlock {
            index: 2,
            state: VhdBlockState::Allocated,
            begin: Some(0x1000),
            end: Some(0x2000),
            stored_sectors: Some(4),
        };
        assert_eq!(half.range(), Some((0x1000, 0x2000)));
        assert_eq!(half.sectors(BLOCK), 8);
        assert!(!half.is_full(BLOCK));

        let full = VhdBlock {
            stored_sectors: Some(8),
            ..half
        };
        assert!(full.is_full(BLOCK));

        // A block that is not in the file names no range: an empty range would be a
        // claim that it occupies nothing rather than that it is absent.
        let absent = VhdBlock {
            state: VhdBlockState::Unallocated,
            begin: None,
            end: None,
            stored_sectors: None,
            ..half
        };
        assert_eq!(absent.range(), None);
        assert!(!absent.state.is_present());
    }
}
