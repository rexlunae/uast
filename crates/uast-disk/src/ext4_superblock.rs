//! The superblock of an ext4 volume.

use serde::{Deserialize, Serialize};

use crate::disk_crc32::crc32c_update;
use crate::{DiskError, Ext4Features};

/// What an ext4 volume says about itself, 1 024 bytes from its start.
///
/// The superblock is always at byte 1 024, whatever the block size, and holds the counts and
/// sizes every other structure is found by. With `metadata_csum` it also carries a CRC-32C over
/// its own bytes, which is kept beside the verdict rather than being trusted or ignored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ext4Superblock {
    pub inodes_count: u32,
    pub blocks_count: u64,
    pub free_blocks: u64,
    pub free_inodes: u32,
    pub first_data_block: u32,
    /// The block size's logarithm, less ten: a block is `1024 << log_block_size` bytes.
    pub log_block_size: u32,
    pub blocks_per_group: u32,
    pub inodes_per_group: u32,
    pub mount_count: u16,
    pub max_mount_count: i16,
    /// 1 clean, 2 errors, 4 orphans being recovered.
    pub state: u16,
    pub revision: u32,
    pub inode_bytes: u16,
    pub features: Ext4Features,
    /// The volume's UUID, in the order it is stored and printed.
    pub uuid: [u8; 16],
    pub volume_name: String,
    pub last_mounted: String,
    /// How many bytes a group descriptor takes.
    pub descriptor_bytes: u16,
    /// The seed the checksums start from, when the volume stores one.
    pub checksum_seed: u32,
    pub checksum: u32,
    /// Whether the checksum is the one the superblock's bytes give, when the volume keeps one.
    pub checksum_ok: Option<bool>,
}

impl Ext4Superblock {
    /// Where the superblock is, whatever the block size.
    pub const OFFSET: u64 = 1024;
    pub const BYTES: u64 = 1024;
    pub const MAGIC: u16 = 0xEF53;

    /// Reads the superblock from its 1 024 bytes.
    pub fn parse(bytes: &[u8]) -> Result<Self, DiskError> {
        if bytes.len() < Self::BYTES as usize {
            return Err(DiskError::Truncated);
        }
        let u16_at = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
        let u32_at = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap_or([0; 4]));
        if u16_at(56) != Self::MAGIC {
            return Err(DiskError::BadMagic {
                expected: "53 ef at byte 56 of the superblock",
                found: [bytes[56], bytes[57], 0, 0],
            });
        }

        let features = Ext4Features {
            compat: u32_at(92),
            incompat: u32_at(96),
            ro_compat: u32_at(100),
        };
        let wide = features.incompat(Ext4Features::BIT64);
        let high = |at: usize| if wide { u64::from(u32_at(at)) << 32 } else { 0 };
        let revision = u32_at(76);
        let checksum = u32_at(1020);

        Ok(Self {
            inodes_count: u32_at(0),
            blocks_count: u64::from(u32_at(4)) | high(0x150),
            free_blocks: u64::from(u32_at(12)) | high(0x158),
            free_inodes: u32_at(16),
            first_data_block: u32_at(20),
            log_block_size: u32_at(24),
            blocks_per_group: u32_at(32),
            inodes_per_group: u32_at(40),
            mount_count: u16_at(52),
            max_mount_count: u16_at(54) as i16,
            state: u16_at(58),
            revision,
            // Revision 0 has fixed 128-byte inodes and no field saying so.
            inode_bytes: if revision == 0 { 128 } else { u16_at(88) },
            features,
            uuid: bytes[104..120].try_into().unwrap_or([0; 16]),
            volume_name: text(&bytes[120..136]),
            last_mounted: text(&bytes[136..200]),
            descriptor_bytes: if wide { u16_at(254) } else { 32 },
            checksum_seed: u32_at(0x270),
            checksum,
            checksum_ok: features
                .ro_compat(Ext4Features::METADATA_CSUM)
                .then(|| crc32c_update(!0, &bytes[..1020]) == checksum),
        })
    }

    /// How many bytes a block holds.
    pub fn block_bytes(&self) -> u64 {
        1024u64 << self.log_block_size.min(16)
    }

    /// How many block groups the volume has.
    pub fn groups(&self) -> u64 {
        self.blocks_count
            .saturating_sub(u64::from(self.first_data_block))
            .div_ceil(u64::from(self.blocks_per_group.max(1)))
    }

    /// The seed every metadata checksum starts from: stored, or else derived from the UUID.
    pub fn seed(&self) -> u32 {
        if self.features.incompat(Ext4Features::CSUM_SEED) {
            self.checksum_seed
        } else {
            crc32c_update(!0, &self.uuid)
        }
    }

    /// Whether metadata checksums are kept, so every structure carries a verdict.
    pub fn has_checksums(&self) -> bool {
        self.features.ro_compat(Ext4Features::METADATA_CSUM)
    }

    /// The UUID as it is printed.
    pub fn uuid_text(&self) -> String {
        uuid_text(&self.uuid)
    }
}

/// Sixteen bytes in stored order, in the grouping a UUID is printed with.
pub(crate) fn uuid_text(bytes: &[u8; 16]) -> String {
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

/// A NUL-padded text field.
fn text(bytes: &[u8]) -> String {
    let end = bytes
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

#[cfg(test)]
mod tests {
    use super::{Ext4Superblock, uuid_text};
    use crate::DiskError;

    #[test]
    fn the_superblock_is_refused_without_its_magic() {
        assert!(matches!(
            Ext4Superblock::parse(&[0u8; 1024]),
            Err(DiskError::BadMagic { .. })
        ));
        assert_eq!(
            Ext4Superblock::parse(&[0u8; 100]),
            Err(DiskError::Truncated)
        );
    }

    #[test]
    fn a_uuid_prints_in_stored_order() {
        let bytes: [u8; 16] = std::array::from_fn(|n| n as u8);
        assert_eq!(uuid_text(&bytes), "00010203-0405-0607-0809-0a0b0c0d0e0f");
    }
}
