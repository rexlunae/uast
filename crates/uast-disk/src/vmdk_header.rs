//! The binary header of a sparse VMDK extent.

use serde::{Deserialize, Serialize};

use crate::DiskError;

/// What a sparse extent says about itself, from its first sector.
///
/// The header is little-endian and counts in 512-byte sectors. It says how large the extent
/// is, how many sectors a grain holds, where the grain directory and its redundant copy are,
/// where an embedded descriptor is, and — through its flags — how a grain table entry is to be
/// read: whether `1` means "a zero grain", and whether grains are compressed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VmdkHeader {
    pub version: u32,
    pub flags: u32,
    /// How many sectors the extent holds.
    pub capacity: u64,
    /// How many sectors one grain holds.
    pub grain_sectors: u64,
    /// Where the embedded descriptor is, in sectors; zero when there is none.
    pub descriptor_offset: u64,
    /// How many sectors the embedded descriptor may fill.
    pub descriptor_sectors: u64,
    /// How many entries one grain table has.
    pub entries_per_table: u32,
    /// Where the redundant grain directory is, in sectors.
    pub redundant_directory_offset: u64,
    /// Where the grain directory is, in sectors, or all ones when it is at the end of a stream.
    pub directory_offset: u64,
    /// How many sectors the metadata before the first grain occupies.
    pub overhead_sectors: u64,
    /// Whether the extent was closed uncleanly.
    pub unclean_shutdown: bool,
    /// Whether the newline-detection characters are the ones the format writes.
    ///
    /// They exist to catch a file that went through a text-mode transfer, which rewrites line
    /// endings; a sparse extent so damaged is binary data with bytes inserted into it.
    pub newlines_ok: bool,
    /// The compression the grains are stored with: 0 none, 1 deflate.
    pub compression: u16,
}

impl VmdkHeader {
    /// How many bytes the header occupies.
    pub const BYTES: u64 = 512;
    /// The four bytes a sparse extent begins with.
    pub const MAGIC: [u8; 4] = *b"KDMV";
    /// The directory offset that means "read the footer for the real one".
    pub const DIRECTORY_AT_END: u64 = u64::MAX;

    /// Flag: the redundant grain directory is in use.
    pub const REDUNDANT_TABLES: u32 = 1 << 1;
    /// Flag: a grain table entry of 1 is a grain that reads as zeros.
    pub const ZERO_GRAINS: u32 = 1 << 2;
    /// Flag: the grains are compressed.
    pub const COMPRESSED: u32 = 1 << 16;
    /// Flag: the extent is a stream of markers.
    pub const MARKERS: u32 = 1 << 17;

    /// Reads the header from its bytes.
    pub fn parse(bytes: &[u8]) -> Result<Self, DiskError> {
        if bytes.len() < Self::BYTES as usize {
            return Err(DiskError::Truncated);
        }
        if bytes[..4] != Self::MAGIC {
            return Err(DiskError::BadMagic {
                expected: "KDMV",
                found: [bytes[0], bytes[1], bytes[2], bytes[3]],
            });
        }
        let version = u32_at(bytes, 4);
        if !(1..=3).contains(&version) {
            return Err(DiskError::Unknown {
                what: "sparse extent version",
                value: u64::from(version),
            });
        }

        Ok(Self {
            version,
            flags: u32_at(bytes, 8),
            capacity: u64_at(bytes, 12),
            grain_sectors: u64_at(bytes, 20),
            descriptor_offset: u64_at(bytes, 28),
            descriptor_sectors: u64_at(bytes, 36),
            entries_per_table: u32_at(bytes, 44),
            redundant_directory_offset: u64_at(bytes, 48),
            directory_offset: u64_at(bytes, 56),
            overhead_sectors: u64_at(bytes, 64),
            unclean_shutdown: bytes[72] != 0,
            newlines_ok: bytes[73..77] == *b"\n \r\n",
            compression: u16::from_le_bytes([bytes[77], bytes[78]]),
        })
    }

    /// Whether the flags say `flag`.
    pub fn has(&self, flag: u32) -> bool {
        self.flags & flag != 0
    }

    /// How many bytes one grain covers.
    pub fn grain_bytes(&self) -> u64 {
        self.grain_sectors.saturating_mul(512)
    }

    /// How many grains one table maps.
    pub fn grains_per_table(&self) -> u64 {
        u64::from(self.entries_per_table)
    }

    /// How many tables the directory has: enough to map every grain of the capacity.
    pub fn tables(&self) -> u64 {
        let span = self.grain_sectors.saturating_mul(self.grains_per_table());
        if span == 0 {
            return 0;
        }
        self.capacity.div_ceil(span)
    }
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap_or([0; 4]))
}

fn u64_at(bytes: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(bytes[at..at + 8].try_into().unwrap_or([0; 8]))
}

#[cfg(test)]
mod tests {
    use super::VmdkHeader;
    use crate::DiskError;

    /// The first 80 bytes of `qemu-img create -f vmdk probe.vmdk 64M`.
    const PROBE: [u8; 80] = [
        0x4b, 0x44, 0x4d, 0x56, 0x01, 0x00, 0x00, 0x00, 0x03, 0x00, 0x00, 0x00, 0x00, 0x00, 0x02,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x14, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x02, 0x00, 0x00, 0x15, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x1e, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x0a, 0x20,
        0x0d, 0x0a, 0x00, 0x00, 0x00,
    ];

    fn probe() -> Vec<u8> {
        let mut bytes = PROBE.to_vec();
        bytes.resize(512, 0);
        bytes
    }

    #[test]
    fn the_header_qemu_writes_is_read() {
        let header = VmdkHeader::parse(&probe()).expect("a header");

        assert_eq!(header.version, 1);
        assert!(header.has(VmdkHeader::REDUNDANT_TABLES));
        assert!(!header.has(VmdkHeader::COMPRESSED));
        assert_eq!(header.capacity, 131_072);
        assert_eq!(header.grain_bytes(), 64 << 10);
        assert_eq!(
            (header.descriptor_offset, header.descriptor_sectors),
            (1, 20)
        );
        assert_eq!(header.entries_per_table, 512);
        assert_eq!(header.redundant_directory_offset, 0x15);
        assert_eq!(header.directory_offset, 0x1e);
        assert_eq!(header.overhead_sectors, 0x80);
        assert!(header.newlines_ok);
        assert!(!header.unclean_shutdown);
        // 64 MiB in 64 KiB grains, 512 to a table: two tables.
        assert_eq!(header.tables(), 2);
    }

    #[test]
    fn a_header_that_went_through_a_text_transfer_says_so() {
        let mut bytes = probe();
        bytes[75] = b'\n';
        assert!(!VmdkHeader::parse(&bytes).expect("a header").newlines_ok);
    }

    #[test]
    fn the_wrong_magic_or_version_is_refused() {
        let mut bytes = probe();
        bytes[0] = b'X';
        assert!(matches!(
            VmdkHeader::parse(&bytes),
            Err(DiskError::BadMagic { .. })
        ));

        let mut bytes = probe();
        bytes[4] = 9;
        assert_eq!(
            VmdkHeader::parse(&bytes),
            Err(DiskError::Unknown {
                what: "sparse extent version",
                value: 9
            })
        );
    }
}
