//! Whether one block of a VDI image is in the file.

use serde::{Deserialize, Serialize};

/// Where the bytes of one block of a virtual disk are.
///
/// The block map has two ways of saying a block is not in the file, and they are different
/// facts: an entry of `0xFFFFFFFF` is a block never written, and `0xFFFFFFFE` is one that was
/// written and then **discarded** — trimmed by the guest, so it reads as zeros even in an
/// image whose unwritten blocks belong to a parent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VdiBlockState {
    /// In the file, at the address the map names.
    Allocated,
    /// Discarded: not in the file, and reads as zeros whatever is beneath the image.
    Discarded,
    /// Never written, and nothing is beneath the image: the block reads as zeros.
    Unallocated,
    /// Never written here. The image beneath this one supplies the block, `level` steps down.
    Parent { level: u32 },
}

impl VdiBlockState {
    /// The map entry for a block that was never written.
    pub const UNALLOCATED: u32 = 0xFFFF_FFFF;
    /// The map entry for a block that was discarded.
    pub const DISCARDED: u32 = 0xFFFF_FFFE;

    /// Whether the block's bytes are in this file.
    pub const fn is_present(self) -> bool {
        matches!(self, Self::Allocated)
    }

    /// Whether the block reads as zeros without anything being read.
    pub const fn reads_as_zeros(self) -> bool {
        matches!(self, Self::Discarded | Self::Unallocated)
    }

    /// The canonical name, which is the text the tree carries.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Allocated => "allocated",
            Self::Discarded => "discarded",
            Self::Unallocated => "unallocated",
            Self::Parent { .. } => "parent",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::VdiBlockState;

    #[test]
    fn the_two_absences_of_the_map_are_different_facts() {
        assert!(VdiBlockState::Allocated.is_present());
        assert!(!VdiBlockState::Allocated.reads_as_zeros());

        // Discarded and never written both read as zeros with nothing beneath the image...
        assert!(VdiBlockState::Discarded.reads_as_zeros());
        assert!(VdiBlockState::Unallocated.reads_as_zeros());
        // ...and a block that belongs to a parent does not.
        assert!(!VdiBlockState::Parent { level: 1 }.reads_as_zeros());
        assert!(!VdiBlockState::Parent { level: 1 }.is_present());

        assert_eq!(VdiBlockState::Discarded.name(), "discarded");
        assert_eq!(VdiBlockState::Unallocated.name(), "unallocated");
        assert_eq!(VdiBlockState::Parent { level: 1 }.name(), "parent");
        assert_eq!(VdiBlockState::Allocated.name(), "allocated");
    }
}
