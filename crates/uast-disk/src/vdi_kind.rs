//! What kind of virtual disk a VDI image is.

use serde::{Deserialize, Serialize};

/// The four kinds of image the VDI header names.
///
/// The kind decides what an absent block means. A **dynamic** image keeps only the blocks
/// that have been written, and one it never wrote reads as zeros; a **fixed** image maps
/// every block when it is created; an **undo** or **differencing** image sits on top of
/// another, and a block it has not written is that image's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VdiKind {
    /// Blocks are written as they are first used.
    Dynamic,
    /// Every block is in the file from the start. The format calls this "static".
    Fixed,
    /// A record of changes over a base image, kept so they can be undone.
    Undo,
    /// A child image whose absent blocks are its parent's.
    Differencing,
}

impl VdiKind {
    /// The kind the header's image type names, when it names one.
    pub const fn of_type(value: u32) -> Option<Self> {
        Some(match value {
            1 => Self::Dynamic,
            2 => Self::Fixed,
            3 => Self::Undo,
            4 => Self::Differencing,
            _ => return None,
        })
    }

    /// The header's image type for this kind.
    pub const fn type_id(self) -> u32 {
        match self {
            Self::Dynamic => 1,
            Self::Fixed => 2,
            Self::Undo => 3,
            Self::Differencing => 4,
        }
    }

    /// The canonical name, which is the text the tree carries.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Dynamic => "dynamic",
            Self::Fixed => "fixed",
            Self::Undo => "undo",
            Self::Differencing => "differencing",
        }
    }

    /// Whether a block this kind has not written reads as zeros.
    ///
    /// Only an image with nothing beneath it can say so; an undo or differencing image's
    /// absent block is somebody else's bytes.
    pub const fn absent_reads_as_zeros(self) -> bool {
        matches!(self, Self::Dynamic | Self::Fixed)
    }
}

#[cfg(test)]
mod tests {
    use super::VdiKind;

    #[test]
    fn the_kinds_round_trip_through_their_type_ids() {
        for kind in [
            VdiKind::Dynamic,
            VdiKind::Fixed,
            VdiKind::Undo,
            VdiKind::Differencing,
        ] {
            assert_eq!(VdiKind::of_type(kind.type_id()), Some(kind), "{kind:?}");
        }
        assert_eq!(VdiKind::of_type(0), None);
        assert_eq!(VdiKind::of_type(5), None);
    }

    #[test]
    fn only_an_image_with_nothing_beneath_it_reads_absence_as_zeros() {
        assert!(VdiKind::Dynamic.absent_reads_as_zeros());
        assert!(VdiKind::Fixed.absent_reads_as_zeros());
        assert!(!VdiKind::Undo.absent_reads_as_zeros());
        assert!(!VdiKind::Differencing.absent_reads_as_zeros());
        assert_eq!(VdiKind::Fixed.name(), "fixed");
    }
}
