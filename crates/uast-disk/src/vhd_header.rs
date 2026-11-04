//! The dynamic header of a VHD image: where the block table is and how big a block is.

use serde::{Deserialize, Serialize};

use crate::DiskError;

/// The header a dynamic or differencing image writes after its footer copy.
///
/// It answers three questions the footer cannot: where the block allocation table is,
/// how many entries it has, and how many bytes a block covers. It also names the parent
/// image, which is the only thing that makes a differencing image readable at all — the
/// blocks this one has not written are read from the image that name points at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VhdHeader {
    /// Where the block allocation table is.
    pub table_offset: u64,
    /// The header's own version.
    pub version: u32,
    /// How many entries the table has, which is how many blocks the disk can hold.
    pub max_entries: u32,
    /// How many bytes one block covers.
    pub block_bytes: u32,
    /// The checksum the header carries.
    pub checksum: u32,
    /// Whether that checksum is the one the header's bytes produce.
    pub checksum_ok: bool,
    /// The parent image's identifier, all zero when there is no parent.
    pub parent_unique_id: [u8; 16],
    /// The parent image's name, when it names one.
    pub parent_name: Option<String>,
}

impl VhdHeader {
    /// How long the dynamic header is.
    pub const BYTES: u64 = 1024;
    /// The eight bytes it begins with.
    pub const COOKIE: [u8; 8] = *b"cxsparse";
    /// The offset of the checksum within the header.
    const CHECKSUM_AT: usize = 36;

    /// Reads the header from its bytes.
    pub fn parse(bytes: &[u8]) -> Result<Self, DiskError> {
        if bytes.len() < Self::BYTES as usize {
            return Err(DiskError::Truncated);
        }
        if bytes[..8] != Self::COOKIE {
            return Err(DiskError::BadMagic {
                expected: "cxsparse",
                found: [bytes[0], bytes[1], bytes[2], bytes[3]],
            });
        }

        let parent_unique_id: [u8; 16] = bytes[40..56].try_into().unwrap_or_default();
        let checksum = u32::from_be_bytes(field(bytes, Self::CHECKSUM_AT));

        Ok(Self {
            table_offset: u64::from_be_bytes(field(bytes, 16)),
            version: u32::from_be_bytes(field(bytes, 24)),
            max_entries: u32::from_be_bytes(field(bytes, 28)),
            block_bytes: u32::from_be_bytes(field(bytes, 32)),
            checksum,
            checksum_ok: checksum == Self::checksum_of(bytes),
            parent_unique_id,
            // The name is UTF-16, which is why a zero parent reads as no name rather than
            // as five hundred and twelve bytes of nothing.
            parent_name: parent_name(&parent_unique_id, &bytes[64..576]),
        })
    }

    /// The checksum the header's bytes produce, with the checksum field counted as zero.
    pub fn checksum_of(bytes: &[u8]) -> u32 {
        let end = Self::CHECKSUM_AT + 4;
        let sum = bytes[..Self::BYTES as usize]
            .iter()
            .enumerate()
            .map(|(index, byte)| {
                if (Self::CHECKSUM_AT..end).contains(&index) {
                    0
                } else {
                    u32::from(*byte)
                }
            })
            .fold(0u32, u32::wrapping_add);

        !sum
    }

    /// How many bytes the table itself occupies.
    pub fn table_bytes(&self) -> u64 {
        u64::from(self.max_entries) * 4
    }

    /// Whether the image says it was built on another one.
    pub fn has_parent(&self) -> bool {
        self.parent_unique_id != [0u8; 16] || self.parent_name.is_some()
    }

    /// How many bytes of the disk the table can address.
    pub fn addressable_bytes(&self) -> u64 {
        u64::from(self.max_entries) * u64::from(self.block_bytes)
    }
}

/// `N` bytes at an offset, as an array.
fn field<const N: usize>(bytes: &[u8], offset: usize) -> [u8; N] {
    bytes
        .get(offset..offset + N)
        .and_then(|slice| slice.try_into().ok())
        .unwrap_or([0u8; N])
}

/// The parent's name, when the header names one.
///
/// The field is UTF-16 and zero-padded, and a header with no parent leaves it entirely
/// zero — so "no parent" and "a parent whose name is empty" have to be told apart by the
/// identifier rather than by the name.
fn parent_name(unique_id: &[u8; 16], field: &[u8]) -> Option<String> {
    if *unique_id == [0u8; 16] {
        return None;
    }

    let units: Vec<u16> = field
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_be_bytes(*pair))
        .take_while(|unit| *unit != 0)
        .collect();
    if units.is_empty() {
        return None;
    }

    Some(String::from_utf16_lossy(&units))
}
