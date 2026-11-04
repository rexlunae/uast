//! Which region of a VHDX file a region-table entry names.

use serde::{Deserialize, Serialize};

use crate::Guid;

/// What a region-table entry says lives at that offset.
///
/// The two the format defines are the block allocation table and the metadata region, and each
/// is identified by a GUID. A third GUID is not an error — the format is extensible by design
/// and says a reader must ignore regions it does not know — so the unknown case carries the
/// identifier rather than being dropped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VhdxRegionKind {
    /// The block allocation table.
    Bat,
    /// The metadata region, which holds the virtual size and the block size.
    Metadata,
    /// A region this reader does not interpret, named by its own GUID.
    Other(Guid),
}

impl VhdxRegionKind {
    /// The identifier the format assigns the block allocation table.
    pub const BAT_GUID: Guid = Guid::from_le_bytes([
        0x66, 0x77, 0xC2, 0x2D, 0x23, 0xF6, 0x00, 0x42, 0x9D, 0x64, 0x11, 0x5E, 0x9B, 0xFD, 0x4A,
        0x08,
    ]);
    /// The identifier the format assigns the metadata region.
    pub const METADATA_GUID: Guid = Guid::from_le_bytes([
        0x06, 0xA2, 0x7C, 0x8B, 0x90, 0x47, 0x9A, 0x4B, 0xB8, 0xFE, 0x57, 0x5F, 0x05, 0x0F, 0x88,
        0x6E,
    ]);

    /// The kind an identifier names.
    pub fn of_guid(guid: Guid) -> Self {
        if guid == Self::BAT_GUID {
            Self::Bat
        } else if guid == Self::METADATA_GUID {
            Self::Metadata
        } else {
            Self::Other(guid)
        }
    }

    /// The canonical name, which is the text the tree carries.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Bat => "bat",
            Self::Metadata => "metadata",
            Self::Other(_) => "other",
        }
    }

    /// The identifier this kind is named by, in the order the file writes it.
    pub fn guid(&self) -> Guid {
        match self {
            Self::Bat => Self::BAT_GUID,
            Self::Metadata => Self::METADATA_GUID,
            Self::Other(guid) => *guid,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::VhdxRegionKind;
    use crate::Guid;

    #[test]
    fn the_two_defined_regions_round_trip_through_their_identifiers() {
        for kind in [VhdxRegionKind::Bat, VhdxRegionKind::Metadata] {
            assert_eq!(VhdxRegionKind::of_guid(kind.guid()), kind, "{kind:?}");
            assert!(!kind.name().is_empty());
        }
        // The identifiers are the ones the specification prints.
        assert_eq!(
            VhdxRegionKind::BAT_GUID.to_string_canonical(),
            "2DC27766-F623-4200-9D64-115E9BFD4A08"
        );
        assert_eq!(
            VhdxRegionKind::METADATA_GUID.to_string_canonical(),
            "8B7CA206-4790-4B9A-B8FE-575F050F886E"
        );
    }

    #[test]
    fn a_region_the_reader_does_not_know_is_named_rather_than_dropped() {
        let other = Guid::from_le_bytes([0xAB; 16]);

        assert_eq!(VhdxRegionKind::of_guid(other), VhdxRegionKind::Other(other));
        assert_eq!(VhdxRegionKind::Other(other).name(), "other");
        assert_eq!(VhdxRegionKind::Other(other).guid(), other);
        // And it is not the nil identifier, which names no region at all.
        assert_ne!(other, Guid::NIL);
    }
}
