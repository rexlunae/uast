//! The metadata a VHDX image states about its virtual disk.

use serde::{Deserialize, Serialize};

use crate::DiskError;
use crate::Guid;

/// The facts a VHDX metadata region holds.
///
/// The region is a small table of named items: each has a GUID, a length and an offset within
/// the region, and the ones that matter here say how large the disk is, how large a block is and
/// how large a sector is. The items are found by identifier rather than by position, which is
/// what makes the region extensible — an item this reader does not know is skipped, not
/// misread as one it does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VhdxMetadata {
    /// How large the virtual disk is.
    pub virtual_bytes: u64,
    /// How many bytes one block covers.
    pub block_bytes: u64,
    /// How large a logical sector is, which is the unit the payload is addressed in.
    pub sector_bytes: u64,
    /// How large a physical sector is, which the payload is aligned to.
    pub physical_sector_bytes: u64,
    /// Whether the image says it has a parent, which makes it a differencing image.
    pub has_parent: bool,
    /// Whether the image was created with its blocks left allocated.
    pub leave_blocks_allocated: bool,
    /// The data the format reserves for a page-83 identity, when the file has one.
    pub page_83: Option<[u8; 16]>,
    /// How many items the table holds, including the ones this reader does not use.
    pub items: u16,
}

impl VhdxMetadata {
    /// The eight bytes the table begins with.
    pub const SIGNATURE: [u8; 8] = *b"metadata";
    /// Where the items begin, and how long each is.
    const ITEMS_AT: usize = 32;
    const ITEM_BYTES: usize = 32;

    /// The item that says how big a block is and whether a parent is behind it.
    const FILE_PARAMETERS: Guid = Guid::from_le_bytes([
        0x37, 0x67, 0xA1, 0xCA, 0x36, 0xFA, 0x43, 0x4D, 0xB3, 0xB6, 0x33, 0xF0, 0xAA, 0x44, 0xE7,
        0x6B,
    ]);
    /// The item that says how large the virtual disk is.
    const VIRTUAL_SIZE: Guid = Guid::from_le_bytes([
        0x24, 0x42, 0xA5, 0x2F, 0x1B, 0xCD, 0x76, 0x48, 0xB2, 0x11, 0x5D, 0xBE, 0xD8, 0x3B, 0xF4,
        0xB8,
    ]);
    /// The item that holds the page-83 identity.
    const PAGE_83: Guid = Guid::from_le_bytes([
        0xAB, 0x12, 0xCA, 0xBE, 0xE6, 0xB2, 0x23, 0x45, 0x93, 0xEF, 0xC3, 0x09, 0xE0, 0x00, 0xC7,
        0x46,
    ]);
    /// The item that says how large a logical sector is.
    const LOGICAL_SECTOR: Guid = Guid::from_le_bytes([
        0x1D, 0xBF, 0x41, 0x81, 0x6F, 0xA9, 0x09, 0x47, 0xBA, 0x47, 0xF2, 0x33, 0xA8, 0xFA, 0xAB,
        0x5F,
    ]);
    /// The item that says how large a physical sector is.
    const PHYSICAL_SECTOR: Guid = Guid::from_le_bytes([
        0xC7, 0x48, 0xA3, 0xCD, 0x5D, 0x44, 0x71, 0x44, 0x9C, 0xC9, 0xE9, 0x88, 0x52, 0x51, 0xC5,
        0x56,
    ]);

    /// Reads the metadata region.
    pub fn parse(bytes: &[u8]) -> Result<Self, DiskError> {
        if bytes.len() < Self::ITEMS_AT {
            return Err(DiskError::Truncated);
        }
        if bytes[..8] != Self::SIGNATURE {
            return Err(DiskError::BadMagic {
                expected: "metadata",
                found: [bytes[0], bytes[1], bytes[2], bytes[3]],
            });
        }

        let items = u16::from_le_bytes(field(bytes, 10));
        let mut metadata = Self {
            virtual_bytes: 0,
            block_bytes: 0,
            // The sector size is stated by its own item, and the format's default when the item
            // is absent is 512 bytes.
            sector_bytes: 512,
            physical_sector_bytes: 512,
            has_parent: false,
            leave_blocks_allocated: false,
            page_83: None,
            items,
        };
        let mut parameters = false;
        let mut size = false;

        for index in 0..usize::from(items) {
            let at = Self::ITEMS_AT + index * Self::ITEM_BYTES;
            let Some(item) = bytes.get(at..at + Self::ITEM_BYTES) else {
                return Err(DiskError::Truncated);
            };
            let identifier = Guid::from_le_bytes(field(item, 0));
            let offset = usize::try_from(u32::from_le_bytes(field(item, 16))).unwrap_or(usize::MAX);
            let length = usize::try_from(u32::from_le_bytes(field(item, 20))).unwrap_or(usize::MAX);
            let value = bytes
                .get(offset..offset.saturating_add(length))
                .ok_or(DiskError::Truncated)?;

            // An item this reader does not know is skipped: the region is extensible by design
            // and a later version of the format may add items to it.
            if identifier == Self::FILE_PARAMETERS && value.len() >= 8 {
                metadata.block_bytes = u64::from(u32::from_le_bytes(field(value, 0)));
                let flags = u32::from_le_bytes(field(value, 4));
                metadata.has_parent = flags & 0x2 != 0;
                metadata.leave_blocks_allocated = flags & 0x1 != 0;
                parameters = true;
            } else if identifier == Self::VIRTUAL_SIZE && value.len() >= 8 {
                metadata.virtual_bytes = u64::from_le_bytes(field(value, 0));
                size = true;
            } else if identifier == Self::PAGE_83 && value.len() >= 16 {
                metadata.page_83 = Some(field(value, 0));
            } else if identifier == Self::LOGICAL_SECTOR && value.len() >= 4 {
                metadata.sector_bytes = u64::from(u32::from_le_bytes(field(value, 0)));
            } else if identifier == Self::PHYSICAL_SECTOR && value.len() >= 4 {
                metadata.physical_sector_bytes = u64::from(u32::from_le_bytes(field(value, 0)));
            }
        }

        // The two items without which the disk cannot be addressed at all: a reader that went on
        // would report a disk of no size and blocks of no length.
        if !parameters {
            return Err(DiskError::Missing {
                what: "file parameters item",
            });
        }
        if !size {
            return Err(DiskError::Missing {
                what: "virtual disk size item",
            });
        }

        Ok(metadata)
    }

    /// How many blocks the virtual disk is made of.
    pub fn blocks(&self) -> u64 {
        self.virtual_bytes.div_ceil(self.block_bytes.max(1))
    }
}

/// `N` bytes at an offset, as an array.
fn field<const N: usize>(bytes: &[u8], offset: usize) -> [u8; N] {
    bytes
        .get(offset..offset + N)
        .and_then(|slice| slice.try_into().ok())
        .unwrap_or([0u8; N])
}
