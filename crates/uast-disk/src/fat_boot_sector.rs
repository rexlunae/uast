//! The boot sector of a FAT volume.

use serde::{Deserialize, Serialize};

use crate::DiskError;

/// What a FAT volume says about itself in its first sector: the BIOS parameter block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FatBootSector {
    /// The tool that formatted the volume, as eight characters.
    pub oem: String,
    pub bytes_per_sector: u16,
    pub sectors_per_cluster: u8,
    pub reserved_sectors: u16,
    pub fat_count: u8,
    /// How many entries the fixed root directory holds; zero on FAT32.
    pub root_entries: u16,
    pub total_sectors: u32,
    pub media: u8,
    /// How many sectors one allocation table occupies.
    pub fat_sectors: u32,
    /// FAT32's root directory cluster; zero otherwise.
    pub root_cluster: u32,
    /// FAT32's FSInfo sector; zero otherwise.
    pub fs_info_sector: u16,
    pub serial: u32,
    pub volume_label: String,
    /// The type string, which is a label rather than the kind.
    pub fs_type: String,
    /// Whether the block has FAT32's layout: no 16-bit table size, and a root directory chain.
    pub fat32_layout: bool,
    /// The one table in use when FAT32 turns mirroring off; `None` while every copy is kept.
    pub active_fat: Option<u8>,
}

impl FatBootSector {
    /// Reads the parameter block from the volume's first sector.
    pub fn parse(bytes: &[u8]) -> Result<Self, DiskError> {
        if bytes.len() < 512 {
            return Err(DiskError::Truncated);
        }
        if bytes[510..512] != [0x55, 0xAA] {
            return Err(DiskError::BadMagic {
                expected: "55 aa at byte 510",
                found: [bytes[510], bytes[511], 0, 0],
            });
        }
        if &bytes[3..11] == b"EXFAT   " {
            return Err(DiskError::Unsupported {
                what: "exFAT volume, which has no FAT parameter block",
            });
        }
        let u16_at = |at: usize| u16::from_le_bytes([bytes[at], bytes[at + 1]]);
        let u32_at = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap_or([0; 4]));

        // FAT32 is the one with no 16-bit table size: its fields after byte 36 are different.
        let fat16_size = u16_at(22);
        let wide = fat16_size == 0;
        let tail = if wide { 64 } else { 36 };
        let has_tail = bytes[tail + 2] == 0x29;
        let total16 = u16_at(19);

        let boot = Self {
            oem: text(&bytes[3..11]),
            bytes_per_sector: u16_at(11),
            sectors_per_cluster: bytes[13],
            reserved_sectors: u16_at(14),
            fat_count: bytes[16],
            root_entries: u16_at(17),
            total_sectors: if total16 != 0 {
                u32::from(total16)
            } else {
                u32_at(32)
            },
            media: bytes[21],
            fat_sectors: if wide {
                u32_at(36)
            } else {
                u32::from(fat16_size)
            },
            root_cluster: if wide { u32_at(44) } else { 0 },
            fs_info_sector: if wide { u16_at(48) } else { 0 },
            serial: if has_tail { u32_at(tail + 3) } else { 0 },
            volume_label: if has_tail {
                text(&bytes[tail + 7..tail + 18])
            } else {
                String::new()
            },
            fs_type: if has_tail {
                text(&bytes[tail + 18..tail + 26])
            } else {
                String::new()
            },
            fat32_layout: wide,
            // FAT32's extended flags: bit 7 stops mirroring, and the low four bits name the table.
            active_fat: (wide && bytes[40] & 0x80 != 0).then_some(bytes[40] & 0x0F),
        };

        if !matches!(boot.bytes_per_sector, 512 | 1024 | 2048 | 4096) {
            return Err(DiskError::Unknown {
                what: "sector size",
                value: u64::from(boot.bytes_per_sector),
            });
        }
        if !boot.sectors_per_cluster.is_power_of_two() {
            return Err(DiskError::Unknown {
                what: "sectors per cluster",
                value: u64::from(boot.sectors_per_cluster),
            });
        }
        if let Some(active) = boot.active_fat.filter(|active| *active >= boot.fat_count) {
            return Err(DiskError::Unknown {
                what: "active allocation table",
                value: u64::from(active),
            });
        }
        if boot.fat_count == 0 || boot.reserved_sectors == 0 || boot.fat_sectors == 0 {
            return Err(DiskError::Missing {
                what: "allocation table geometry",
            });
        }

        Ok(boot)
    }

    /// How many bytes a cluster holds.
    pub fn cluster_bytes(&self) -> u64 {
        u64::from(self.bytes_per_sector) * u64::from(self.sectors_per_cluster)
    }

    /// Where the first allocation table begins.
    pub fn fat_offset(&self) -> u64 {
        u64::from(self.reserved_sectors) * u64::from(self.bytes_per_sector)
    }

    /// How many bytes one allocation table occupies.
    pub fn fat_bytes(&self) -> u64 {
        u64::from(self.fat_sectors) * u64::from(self.bytes_per_sector)
    }

    /// Where the fixed root directory begins, on FAT12 and FAT16.
    pub fn root_offset(&self) -> u64 {
        self.fat_offset() + u64::from(self.fat_count) * self.fat_bytes()
    }

    /// Where cluster 2, the first data cluster, begins.
    pub fn data_offset(&self) -> u64 {
        let root = (u64::from(self.root_entries) * 32).div_ceil(u64::from(self.bytes_per_sector))
            * u64::from(self.bytes_per_sector);
        self.root_offset() + root
    }

    /// How many data clusters the volume has, which decides its kind.
    pub fn clusters(&self) -> u64 {
        let total = u64::from(self.total_sectors) * u64::from(self.bytes_per_sector);
        total.saturating_sub(self.data_offset()) / self.cluster_bytes()
    }
}

/// A space-padded text field, without its padding.
fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use super::FatBootSector;
    use crate::DiskError;

    /// A FAT32 parameter block with two tables, and `flags` as its extended flags.
    fn fat32(flags: u8) -> Vec<u8> {
        let mut bytes = vec![0u8; 512];
        bytes[11..13].copy_from_slice(&512u16.to_le_bytes());
        bytes[13] = 1;
        bytes[14..16].copy_from_slice(&32u16.to_le_bytes());
        bytes[16] = 2;
        bytes[32..36].copy_from_slice(&200_000u32.to_le_bytes());
        bytes[36..40].copy_from_slice(&1600u32.to_le_bytes());
        bytes[40] = flags;
        bytes[44..48].copy_from_slice(&2u32.to_le_bytes());
        bytes[66] = 0x29;
        bytes[82..90].copy_from_slice(b"FAT32   ");
        bytes[510..512].copy_from_slice(&[0x55, 0xAA]);
        bytes
    }

    #[test]
    fn fat32_names_its_active_table_only_when_mirroring_is_off() {
        let mirrored = FatBootSector::parse(&fat32(0x01)).expect("a boot sector");
        assert!(mirrored.fat32_layout);
        assert_eq!(mirrored.active_fat, None);
        assert_eq!(mirrored.fs_type, "FAT32");

        let single = FatBootSector::parse(&fat32(0x81)).expect("a boot sector");
        assert_eq!(single.active_fat, Some(1));

        assert!(matches!(
            FatBootSector::parse(&fat32(0x82)),
            Err(DiskError::Unknown { .. })
        ));
    }
}
