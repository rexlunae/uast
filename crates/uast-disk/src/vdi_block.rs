//! One block of a VDI image: where it is, and whether it is there.

use serde::{Deserialize, Serialize};

use crate::VdiBlockState;

/// One block of the virtual disk.
///
/// The block map's entry for a block is either a sentinel saying it is not in the file, or
/// the number of a block in the data area — so a block's address is the data area's start
/// plus that number times the block size, and two virtual blocks may sit in the file in any
/// order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct VdiBlock {
    /// Where the block sits in the map, which is where it sits on the virtual disk.
    pub index: u32,
    /// Whether this file holds it, and if not, what does.
    pub state: VdiBlockState,
    /// The block's number in the data area, when it is in the file.
    pub slot: Option<u32>,
    /// The block's bytes in the file, when it is in the file at all.
    pub begin: Option<u64>,
    /// The end of that range.
    pub end: Option<u64>,
}

impl VdiBlock {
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
    use super::VdiBlock;
    use crate::VdiBlockState;

    #[test]
    fn a_block_in_the_file_names_its_range_and_one_absent_names_none() {
        let present = VdiBlock {
            index: 3,
            state: VdiBlockState::Allocated,
            slot: Some(0),
            begin: Some(0x400),
            end: Some(0x10_0400),
        };
        assert_eq!(present.range(), Some((0x400, 0x10_0400)));

        // An absent block names no range: an empty range would be a claim that it occupies
        // nothing rather than that it is not here.
        let absent = VdiBlock {
            state: VdiBlockState::Unallocated,
            slot: None,
            begin: None,
            end: None,
            ..present
        };
        assert_eq!(absent.range(), None);
    }
}
