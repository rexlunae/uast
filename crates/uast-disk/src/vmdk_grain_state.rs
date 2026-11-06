//! Whether one grain of a sparse VMDK extent is in the file.

use serde::{Deserialize, Serialize};

/// Where the bytes of one grain are.
///
/// A grain table entry is a sector address or one of two sentinels: `0`, a grain never
/// written, and — when the header's flags allow it — `1`, a grain written as zeros. An
/// unwritten grain reads as zeros in a disk with no parent and as the parent's bytes in a
/// child; a zero grain is zeros either way, which is why the two are different states.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VmdkGrainState {
    /// In the file, uncompressed, at the address the table names.
    Present,
    /// In the file as a compressed stream, which begins where the table says.
    Compressed,
    /// Written as zeros: no bytes in the file, and zeros whatever is beneath the disk.
    Zero,
    /// Never written, and nothing is beneath the disk: the grain reads as zeros.
    Unallocated,
    /// Never written here. The disk beneath this one supplies it, `level` steps down.
    Parent { level: u32 },
    /// Never written, in an extent that carries no descriptor: the descriptor that says whether
    /// the disk has a parent is another file, so the grain is zeros or the parent's and this
    /// file alone cannot say which.
    Undetermined,
}

impl VmdkGrainState {
    /// Whether the grain's bytes are in this file.
    pub const fn is_present(self) -> bool {
        matches!(self, Self::Present | Self::Compressed)
    }

    /// Whether the grain reads as zeros without anything being read.
    pub const fn reads_as_zeros(self) -> bool {
        matches!(self, Self::Zero | Self::Unallocated)
    }

    /// The canonical name, which is the text the tree carries.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Present => "present",
            Self::Compressed => "compressed",
            Self::Zero => "zero",
            Self::Unallocated => "unallocated",
            Self::Parent { .. } => "parent",
            Self::Undetermined => "undetermined",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::VmdkGrainState;

    #[test]
    fn a_zero_grain_and_an_unwritten_one_are_different_facts() {
        assert!(VmdkGrainState::Present.is_present());
        assert!(VmdkGrainState::Compressed.is_present());
        assert!(VmdkGrainState::Zero.reads_as_zeros());
        assert!(VmdkGrainState::Unallocated.reads_as_zeros());
        assert!(!VmdkGrainState::Parent { level: 1 }.reads_as_zeros());
        assert!(!VmdkGrainState::Undetermined.reads_as_zeros());
        assert!(!VmdkGrainState::Zero.is_present());
        assert_eq!(VmdkGrainState::Compressed.name(), "compressed");
        assert_eq!(VmdkGrainState::Parent { level: 2 }.name(), "parent");
    }
}
