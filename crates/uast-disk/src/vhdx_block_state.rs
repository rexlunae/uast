//! Whether one block of a VHDX image is in the file.

use serde::{Deserialize, Serialize};

/// The state a block allocation table entry names, in three bits.
///
/// The format defines six states and leaves two values of the field unassigned, which is why
/// this is a closed set with a fallible constructor rather than a bit test: an entry whose
/// state bits read `4` says nothing defined, and a reader that guessed would decide how the
/// payload is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VhdxBlockState {
    /// In the file: the entry gives the block's offset.
    FullyPresent,
    /// In the file with a sector bitmap: some of its sectors come from a parent image.
    PartiallyPresent,
    /// Not in the file, and the format says its contents are undefined: it reads as zeros.
    Undefined,
    /// Not in the file, and stated to be zeros rather than merely unwritten.
    Zero,
    /// Not in the file, and the entry's offset is uninitialized: it reads as zeros.
    Unmapped,
    /// Not in the file at all.
    Absent,
}

impl VhdxBlockState {
    /// The state a table entry's three state bits name, when they name one.
    pub const fn of_bits(bits: u64) -> Option<Self> {
        Some(match bits & 0x7 {
            0 => Self::Absent,
            1 => Self::Undefined,
            2 => Self::Zero,
            3 => Self::Unmapped,
            6 => Self::FullyPresent,
            7 => Self::PartiallyPresent,
            // Four and five are not states the format assigns: a file that uses them is
            // describing its payload in a way no reader can follow.
            _ => return None,
        })
    }

    /// Whether the block's bytes are in this file.
    pub const fn is_present(self) -> bool {
        matches!(self, Self::FullyPresent | Self::PartiallyPresent)
    }

    /// Whether a block in this state reads as zeros.
    ///
    /// The three absent states all read as zeros, which is what makes them different from a
    /// state that names a parent: a VHDX block never reads as another file's bytes unless it is
    /// partially present and has a sector bitmap saying so.
    pub const fn reads_as_zeros(self) -> bool {
        !self.is_present()
    }

    /// The canonical name, which is the text the tree carries.
    pub const fn name(self) -> &'static str {
        match self {
            Self::FullyPresent => "fully-present",
            Self::PartiallyPresent => "partially-present",
            Self::Undefined => "undefined",
            Self::Zero => "zero",
            Self::Unmapped => "unmapped",
            Self::Absent => "absent",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::VhdxBlockState;

    #[test]
    fn the_three_state_bits_name_the_six_states() {
        for (bits, state) in [
            (0u64, VhdxBlockState::Absent),
            (1, VhdxBlockState::Undefined),
            (2, VhdxBlockState::Zero),
            (3, VhdxBlockState::Unmapped),
            (6, VhdxBlockState::FullyPresent),
            (7, VhdxBlockState::PartiallyPresent),
        ] {
            assert_eq!(VhdxBlockState::of_bits(bits), Some(state), "{bits}");
            assert!(!state.name().is_empty());
        }

        // The bits are the low three: the rest of the entry is the offset.
        assert_eq!(
            VhdxBlockState::of_bits(0x0800_0000_0000_0006),
            Some(VhdxBlockState::FullyPresent)
        );

        // Four and five are unassigned, and a reader that guessed would be inventing the
        // layout of the payload.
        for bits in [4, 5] {
            assert_eq!(VhdxBlockState::of_bits(bits), None, "{bits}");
        }
    }

    #[test]
    fn only_a_present_block_is_in_the_file() {
        assert!(VhdxBlockState::FullyPresent.is_present());
        assert!(VhdxBlockState::PartiallyPresent.is_present());
        assert!(!VhdxBlockState::FullyPresent.reads_as_zeros());

        for state in [
            VhdxBlockState::Undefined,
            VhdxBlockState::Zero,
            VhdxBlockState::Unmapped,
            VhdxBlockState::Absent,
        ] {
            assert!(!state.is_present(), "{state:?}");
            assert!(state.reads_as_zeros(), "{state:?}");
        }
    }
}
