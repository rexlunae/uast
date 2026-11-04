//! Whether one block of a VHD image is in the file.

use serde::{Deserialize, Serialize};

/// Where the bytes of one block of a virtual disk are.
///
/// A block is the unit VHD addresses, and it has four states rather than two: it can be
/// in the file with some of its sectors stored, in the file with none of them (allocated
/// and empty), absent with nothing behind it (reads as zeros), or absent with a parent
/// image behind it (reads as the parent's bytes). The last two look alike from the
/// allocation table alone and are different facts, so they are different states.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VhdBlockState {
    /// In the file, and the bitmap marks at least one sector as stored.
    Allocated,
    /// In the file with none of its sectors written, and no parent behind it: allocated,
    /// and reading as zeros.
    Zero,
    /// Not in the file, and nothing is behind it: the block reads as zeros.
    Unallocated,
    /// Not in this file. The image this one was built from supplies the block, `level`
    /// steps up the chain.
    Parent { level: u32 },
}

impl VhdBlockState {
    /// Whether the block's bytes are in this file.
    pub const fn is_present(self) -> bool {
        matches!(self, Self::Allocated | Self::Zero)
    }

    /// The canonical name, which is the text the tree carries.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Allocated => "allocated",
            Self::Zero => "zero",
            Self::Unallocated => "unallocated",
            Self::Parent { .. } => "parent",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::VhdBlockState;

    #[test]
    fn a_block_in_the_file_says_so_and_one_behind_it_says_that() {
        assert!(VhdBlockState::Allocated.is_present());
        // An allocated block whose bitmap marks nothing is still in the file.
        assert!(VhdBlockState::Zero.is_present());
        assert_eq!(VhdBlockState::Zero.name(), "zero");

        // The two absences are different facts: zeros here, or somebody else's bytes.
        assert!(!VhdBlockState::Unallocated.is_present());
        assert!(!VhdBlockState::Parent { level: 1 }.is_present());
        assert_eq!(VhdBlockState::Unallocated.name(), "unallocated");
        assert_eq!(VhdBlockState::Parent { level: 1 }.name(), "parent");
        assert_eq!(VhdBlockState::Allocated.name(), "allocated");
    }
}
