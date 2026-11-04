//! What kind of virtual disk a VHD image is.

use serde::{Deserialize, Serialize};

/// The three kinds of virtual disk the VHD footer names.
///
/// The kind decides what the rest of the file holds: a **fixed** image is a plain disk
/// with a footer after it, a **dynamic** one keeps only the blocks that have been
/// written and states where they are in an allocation table, and a **differencing** one
/// is a dynamic image whose absent blocks come from the image it was built from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VhdKind {
    /// A disk's worth of bytes, then the footer.
    Fixed,
    /// A footer copy, a dynamic header, an allocation table, and the blocks that exist.
    Dynamic,
    /// A dynamic image with a parent that supplies the blocks this one has not written.
    Differencing,
}

impl VhdKind {
    /// The footer's disk type for a fixed image.
    pub const FIXED: u32 = 2;
    /// The footer's disk type for a dynamic image.
    pub const DYNAMIC: u32 = 3;
    /// The footer's disk type for a differencing image.
    pub const DIFFERENCING: u32 = 4;

    /// The kind a footer's disk type names, when it names one.
    pub const fn of_type(value: u32) -> Option<Self> {
        Some(match value {
            Self::FIXED => Self::Fixed,
            Self::DYNAMIC => Self::Dynamic,
            Self::DIFFERENCING => Self::Differencing,
            _ => return None,
        })
    }

    /// The footer's disk type for this kind.
    pub const fn type_id(self) -> u32 {
        match self {
            Self::Fixed => Self::FIXED,
            Self::Dynamic => Self::DYNAMIC,
            Self::Differencing => Self::DIFFERENCING,
        }
    }

    /// The canonical name, which is the text the tree carries.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Fixed => "fixed",
            Self::Dynamic => "dynamic",
            Self::Differencing => "differencing",
        }
    }

    /// Whether an absent block of this kind reads as zeros.
    ///
    /// A dynamic image has nothing behind it, so a block it never wrote is zeros; a
    /// differencing one has a parent, and the block is the parent's.
    pub const fn absent_reads_as_zeros(self) -> bool {
        matches!(self, Self::Fixed | Self::Dynamic)
    }
}

#[cfg(test)]
mod tests {
    use super::VhdKind;

    #[test]
    fn kinds_round_trip_through_the_footer_type() {
        for (kind, value) in [
            (VhdKind::Fixed, 2u32),
            (VhdKind::Dynamic, 3),
            (VhdKind::Differencing, 4),
        ] {
            assert_eq!(kind.type_id(), value);
            assert_eq!(VhdKind::of_type(value), Some(kind), "{kind:?}");
            assert!(!kind.name().is_empty());
        }

        // The footer's other values are not kinds, and the format does not define
        // them — a guess would decide how the payload is read.
        for value in [0, 1, 5, 6, 0xFFFF_FFFF] {
            assert_eq!(VhdKind::of_type(value), None, "{value}");
        }
    }

    #[test]
    fn only_a_differencing_image_reads_absent_blocks_from_elsewhere() {
        assert!(VhdKind::Fixed.absent_reads_as_zeros());
        assert!(VhdKind::Dynamic.absent_reads_as_zeros());
        assert!(!VhdKind::Differencing.absent_reads_as_zeros());
    }
}
