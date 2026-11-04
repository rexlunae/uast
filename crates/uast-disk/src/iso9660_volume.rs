//! One volume descriptor of an ISO 9660 image.

use serde::{Deserialize, Serialize};

use crate::Iso9660Record;

/// What a volume descriptor says the image is.
///
/// The descriptor is the image's own account of itself: a system identifier, a
/// volume identifier, how many sectors the volume occupies, the size of a sector,
/// and the record of the root directory. Every number in it is written **twice**,
/// little-endian and big-endian, and [`Iso9660Image::read`] refuses a descriptor
/// whose two copies disagree — the redundancy is a claim the format makes, so the
/// agreement is the fact.
///
/// [`Iso9660Image::read`]: crate::Iso9660Image::read
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Iso9660Volume {
    /// Which descriptor this is: 1 for the primary one, 2 for a supplementary.
    pub descriptor_type: u8,
    /// The identifier the image gives its producing system.
    pub system_id: String,
    /// The identifier the image gives itself.
    pub volume_id: String,
    /// How many sectors the volume occupies.
    pub volume_space_size: u32,
    /// How many bytes one sector is.
    pub logical_block_size: u16,
    /// How many bytes the path table is.
    pub path_table_size: u32,
    /// The record of the root directory.
    pub root: Iso9660Record,
}

impl Iso9660Volume {
    /// The length of a volume descriptor, which is one sector.
    pub const DESCRIPTOR_BYTES: usize = 2048;

    /// The sector the volume descriptors start at, which the format fixes.
    pub const FIRST_DESCRIPTOR_LBA: u64 = 16;

    /// The identifier every descriptor begins with.
    pub const IDENTIFIER: &'static [u8; 5] = b"CD001";

    /// Whether this descriptor is the primary one, rather than a supplementary.
    pub fn is_primary(&self) -> bool {
        self.descriptor_type == 1
    }

    /// The volume's size in bytes, from the sectors it claims.
    pub fn bytes(&self) -> u64 {
        u64::from(self.volume_space_size) * u64::from(self.logical_block_size)
    }
}
