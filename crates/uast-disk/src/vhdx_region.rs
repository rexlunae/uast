//! One entry of a VHDX region table: what lives where.

use serde::{Deserialize, Serialize};

use crate::DiskError;
use crate::Guid;
use crate::VhdxRegionKind;
use crate::disk_crc32::crc32c;

/// One region of the file, as the region table names it.
///
/// The region table is the file's map of itself: the two headers are at fixed offsets because a
/// reader has to find them before it knows anything, and everything else — the block allocation
/// table, the metadata — is placed by an entry here. A region may be **required**, which the
/// format defines as "a reader that does not understand this must refuse the file" rather than
/// read on without it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct VhdxRegion {
    /// The region, as its identifier names it.
    pub kind: VhdxRegionKind,
    /// Where it starts.
    pub offset: u64,
    /// How long it is.
    pub bytes: u64,
    /// Whether a reader that cannot interpret the region has to refuse the file.
    pub required: bool,
}

impl VhdxRegion {
    /// How long a region table is.
    pub const BYTES: u64 = 64 * 1024;
    /// The four bytes it begins with.
    pub const SIGNATURE: [u8; 4] = *b"regi";
    /// The offsets of its two copies, which the format requires to be identical.
    pub const OFFSETS: [u64; 2] = [0x3_0000, 0x4_0000];
    /// Where its entries begin, and how long each is.
    const ENTRIES_AT: usize = 16;
    const ENTRY_BYTES: usize = 32;
    /// The offset of the checksum within the table.
    const CHECKSUM_AT: usize = 4;

    /// Reads a region table's entries.
    pub fn parse(bytes: &[u8]) -> Result<Vec<Self>, DiskError> {
        if bytes.len() < Self::BYTES as usize {
            return Err(DiskError::Truncated);
        }
        if bytes[..4] != Self::SIGNATURE {
            return Err(DiskError::BadMagic {
                expected: "regi",
                found: [bytes[0], bytes[1], bytes[2], bytes[3]],
            });
        }

        let count = usize::try_from(u32::from_le_bytes(field(bytes, 8))).unwrap_or(0);
        (0..count)
            .map(|index| {
                let at = Self::ENTRIES_AT + index * Self::ENTRY_BYTES;
                let entry = bytes
                    .get(at..at + Self::ENTRY_BYTES)
                    .ok_or(DiskError::Truncated)?;

                Ok(Self {
                    kind: VhdxRegionKind::of_guid(Guid::from_le_bytes(field(entry, 0))),
                    offset: u64::from_le_bytes(field(entry, 16)),
                    bytes: u64::from(u32::from_le_bytes(field(entry, 24))),
                    required: u32::from_le_bytes(field(entry, 28)) & 1 != 0,
                })
            })
            .collect()
    }

    /// Whether a region table's bytes check out.
    pub fn checksum_ok(bytes: &[u8]) -> bool {
        let stored = u32::from_le_bytes(field(bytes, Self::CHECKSUM_AT));

        stored == Self::checksum_of(bytes)
    }

    /// The checksum a region table's bytes produce, with the checksum field counted as zero.
    pub fn checksum_of(bytes: &[u8]) -> u32 {
        let mut copy = bytes[..Self::BYTES as usize].to_vec();
        copy[Self::CHECKSUM_AT..Self::CHECKSUM_AT + 4].fill(0);

        crc32c(&copy)
    }
}

/// `N` bytes at an offset, as an array.
fn field<const N: usize>(bytes: &[u8], offset: usize) -> [u8; N] {
    bytes
        .get(offset..offset + N)
        .and_then(|slice| slice.try_into().ok())
        .unwrap_or([0u8; N])
}
