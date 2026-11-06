//! The superblock of a squashfs image.

use serde::{Deserialize, Serialize};

use crate::{DiskError, SquashfsCompression, SquashfsFlags};

/// What a squashfs image says about itself, in its first 96 bytes.
///
/// The superblock is the one part of the image that is never compressed. It holds the counts,
/// the block size, the compressor and the flags, and the absolute offset of every table — so it
/// is the index the rest of the image is read through.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SquashfsSuperblock {
    pub inode_count: u32,
    /// When the image was made, in seconds since 1970.
    pub modified: u32,
    /// How many bytes a data block holds before compression.
    pub block_bytes: u32,
    pub fragment_count: u32,
    pub compression: SquashfsCompression,
    /// The block size's base-two logarithm, which must agree with the block size.
    pub block_log: u16,
    pub flags: SquashfsFlags,
    pub id_count: u16,
    pub version_major: u16,
    pub version_minor: u16,
    /// Where the root directory's inode is, as a metadata reference.
    pub root_inode: u64,
    /// How many bytes of the file the image uses.
    pub bytes_used: u64,
    pub id_table: u64,
    pub xattr_table: u64,
    pub inode_table: u64,
    pub directory_table: u64,
    pub fragment_table: u64,
    pub export_table: u64,
}

impl SquashfsSuperblock {
    /// How many bytes the superblock occupies.
    pub const BYTES: u64 = 96;
    /// The four bytes an image begins with.
    pub const MAGIC: [u8; 4] = *b"hsqs";
    /// The offset that means "this table is not present".
    pub const ABSENT: u64 = u64::MAX;

    /// Reads the superblock from its bytes.
    pub fn parse(bytes: &[u8]) -> Result<Self, DiskError> {
        if bytes.len() < Self::BYTES as usize {
            return Err(DiskError::Truncated);
        }
        if bytes[..4] != Self::MAGIC {
            return Err(DiskError::BadMagic {
                expected: "hsqs",
                found: [bytes[0], bytes[1], bytes[2], bytes[3]],
            });
        }
        let u16_at = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
        let u32_at = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap_or([0; 4]));
        let u64_at = |at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap_or([0; 8]));

        let superblock = Self {
            inode_count: u32_at(4),
            modified: u32_at(8),
            block_bytes: u32_at(12),
            fragment_count: u32_at(16),
            compression: SquashfsCompression::from_id(u16_at(20)),
            block_log: u16_at(22),
            flags: SquashfsFlags(u16_at(24)),
            id_count: u16_at(26),
            version_major: u16_at(28),
            version_minor: u16_at(30),
            root_inode: u64_at(32),
            bytes_used: u64_at(40),
            id_table: u64_at(48),
            xattr_table: u64_at(56),
            inode_table: u64_at(64),
            directory_table: u64_at(72),
            fragment_table: u64_at(80),
            export_table: u64_at(88),
        };

        // Versions before 4 are big- or little-endian by host and lay their inodes out
        // differently; reading one as version 4 would be reading noise.
        if superblock.version_major != 4 {
            return Err(DiskError::Unsupported {
                what: "squashfs version other than 4",
            });
        }
        // The block size is stated twice, as a number and as its logarithm.
        if u64::from(superblock.block_bytes) != 1u64 << superblock.block_log.min(63) {
            return Err(DiskError::Disagreement {
                what: "block size and its logarithm",
                first: u64::from(superblock.block_bytes),
                second: u64::from(superblock.block_log),
            });
        }

        Ok(superblock)
    }
}

#[cfg(test)]
mod tests {
    use super::SquashfsSuperblock;
    use crate::{DiskError, SquashfsCompression, SquashfsFlags};

    /// The superblock of a small `mksquashfs -comp gzip` image.
    const PROBE: [u8; 96] = [
        0x68, 0x73, 0x71, 0x73, 0x06, 0x00, 0x00, 0x00, 0xc1, 0x8b, 0xed, 0x6a, 0x00, 0x00, 0x02,
        0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x00, 0x11, 0x00, 0xc0, 0x00, 0x01, 0x00, 0x04, 0x00,
        0x00, 0x00, 0xad, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x59, 0x95, 0x04, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x51, 0x95, 0x04, 0x00, 0x00, 0x00, 0x00, 0x00, 0xff, 0xff, 0xff, 0xff,
        0xff, 0xff, 0xff, 0xff, 0x52, 0x94, 0x04, 0x00, 0x00, 0x00, 0x00, 0x00, 0xbc, 0x94, 0x04,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x21, 0x95, 0x04, 0x00, 0x00, 0x00, 0x00, 0x00, 0x43, 0x95,
        0x04, 0x00, 0x00, 0x00, 0x00, 0x00,
    ];

    #[test]
    fn the_superblock_mksquashfs_writes_is_read() {
        let superblock = SquashfsSuperblock::parse(&PROBE).expect("a superblock");

        assert_eq!(superblock.inode_count, 6);
        assert_eq!(superblock.block_bytes, 128 << 10);
        assert_eq!(superblock.block_log, 17);
        assert_eq!(superblock.fragment_count, 1);
        assert_eq!(superblock.compression, SquashfsCompression::Gzip);
        assert!(superblock.flags.has(SquashfsFlags::EXPORTABLE));
        assert_eq!(superblock.id_count, 1);
        assert_eq!((superblock.version_major, superblock.version_minor), (4, 0));
        assert_eq!(superblock.bytes_used, 300_377);
        assert_eq!(superblock.xattr_table, SquashfsSuperblock::ABSENT);
        assert!(superblock.inode_table < superblock.directory_table);
    }

    #[test]
    fn a_block_size_its_logarithm_disagrees_with_is_refused() {
        let mut bytes = PROBE;
        bytes[22] = 16;
        assert!(matches!(
            SquashfsSuperblock::parse(&bytes),
            Err(DiskError::Disagreement { .. })
        ));

        let mut bytes = PROBE;
        bytes[28] = 3;
        assert!(matches!(
            SquashfsSuperblock::parse(&bytes),
            Err(DiskError::Unsupported { .. })
        ));
    }
}
