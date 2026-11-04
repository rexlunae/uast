//! One of the two headers a VHDX image states itself in.

use serde::{Deserialize, Serialize};

use crate::DiskError;
use crate::Guid;
use crate::disk_crc32::crc32c;

/// A VHDX header, of which the file holds two.
///
/// The format writes the same header at two fixed offsets and calls them A and B. Each carries
/// a **sequence number** that increases every time the header is written, so the newer one is
/// the current one — and "newer" is a comparison, not a position, which is exactly the fact a
/// reader has to keep instead of silently taking the first. The other copy is the same header
/// as it was written last time, so the two are also a redundant pair whose disagreement says
/// something went wrong between the writes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VhdxHeader {
    /// How many times this header has been written; the larger of the two is the current one.
    pub sequence: u64,
    /// The identifier of the file, which changes when the file is copied.
    pub file_write_guid: Guid,
    /// The identifier of the payload, which changes when the payload is written.
    pub data_write_guid: Guid,
    /// The identifier of the log, which is all zero when there is no log in use.
    pub log_guid: Guid,
    /// The version of the log format.
    pub log_version: u16,
    /// The version of the file format.
    pub version: u16,
    /// How long the log region is.
    pub log_length: u32,
    /// Where the log region is.
    pub log_offset: u64,
    /// The checksum the header carries.
    pub checksum: u32,
    /// Whether that checksum is what the header's own bytes produce.
    pub checksum_ok: bool,
}

impl VhdxHeader {
    /// How long a header is.
    pub const BYTES: u64 = 4096;
    /// The four bytes it begins with.
    pub const SIGNATURE: [u8; 4] = *b"head";
    /// The offset of the first copy, and of the second.
    pub const OFFSETS: [u64; 2] = [0x1_0000, 0x2_0000];
    /// The offset of the checksum within the header.
    const CHECKSUM_AT: usize = 4;

    /// Reads a header from its 4 KiB.
    pub fn parse(bytes: &[u8]) -> Result<Self, DiskError> {
        if bytes.len() < Self::BYTES as usize {
            return Err(DiskError::Truncated);
        }
        if bytes[..4] != Self::SIGNATURE {
            return Err(DiskError::BadMagic {
                expected: "head",
                found: [bytes[0], bytes[1], bytes[2], bytes[3]],
            });
        }

        let checksum = u32::from_le_bytes(field(bytes, Self::CHECKSUM_AT));

        Ok(Self {
            sequence: u64::from_le_bytes(field(bytes, 8)),
            file_write_guid: Guid::from_le_bytes(field(bytes, 16)),
            data_write_guid: Guid::from_le_bytes(field(bytes, 32)),
            log_guid: Guid::from_le_bytes(field(bytes, 48)),
            log_version: u16::from_le_bytes(field(bytes, 64)),
            version: u16::from_le_bytes(field(bytes, 66)),
            log_length: u32::from_le_bytes(field(bytes, 68)),
            log_offset: u64::from_le_bytes(field(bytes, 72)),
            checksum,
            checksum_ok: checksum == Self::checksum_of(bytes),
        })
    }

    /// The checksum a header's bytes produce, with the checksum field counted as zero.
    pub fn checksum_of(bytes: &[u8]) -> u32 {
        let mut copy = bytes[..Self::BYTES as usize].to_vec();
        copy[Self::CHECKSUM_AT..Self::CHECKSUM_AT + 4].fill(0);

        crc32c(&copy)
    }

    /// Whether this header says the file was left with a log to replay.
    ///
    /// A file whose log is clean names no log identifier; a file that was being written when it
    /// stopped names one, and the log region holds the entries that make it whole again.
    pub fn has_log(&self) -> bool {
        !self.log_guid.is_nil()
    }

    /// Whether this is the same header as another, apart from how often it was written.
    ///
    /// The two copies are two generations of one header, so what has to match is what names the
    /// *file* and its log: the file's identifier, the log's placement, and the format versions.
    /// `data_write_guid` is deliberately **not** compared: the format reissues it whenever the
    /// payload changes, so two generations of a file that was written between them differ there.
    /// A real `qemu-img` image does exactly that — its copies agree on the file's identity and
    /// differ in the payload's.
    pub fn agrees_with(&self, other: &Self) -> bool {
        self.file_write_guid == other.file_write_guid
            && self.log_guid == other.log_guid
            && self.log_version == other.log_version
            && self.version == other.version
            && self.log_length == other.log_length
            && self.log_offset == other.log_offset
    }
}

/// `N` bytes at an offset, as an array.
fn field<const N: usize>(bytes: &[u8], offset: usize) -> [u8; N] {
    bytes
        .get(offset..offset + N)
        .and_then(|slice| slice.try_into().ok())
        .unwrap_or([0u8; N])
}
