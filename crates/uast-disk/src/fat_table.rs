//! The allocation table of a FAT volume, as far as its clusters reach.

use std::io::{Read, Seek};

use crate::disk_source::Source;
use crate::{DiskError, FatBootSector, FatKind};

/// The largest allocation table this reader will hold: a 2 TB FAT32 volume at 32 KiB clusters.
const MAX_TABLE_BYTES: u64 = 64 << 20;

/// The first allocation table, as far as the volume's clusters reach.
pub(crate) struct FatTable {
    pub(crate) kind: FatKind,
    pub(crate) bytes: Vec<u8>,
}

impl FatTable {
    pub(crate) fn read<R: Read + Seek>(
        source: &mut Source<R>,
        boot: &FatBootSector,
        kind: FatKind,
        clusters: u64,
    ) -> Result<Self, DiskError> {
        let entries = clusters + 2;
        let needed = match kind {
            FatKind::Fat12 => entries + entries.div_ceil(2),
            FatKind::Fat16 => entries * 2,
            FatKind::Fat32 => entries * 4,
        };
        if needed > boot.fat_bytes() {
            return Err(DiskError::Disagreement {
                what: "cluster count and allocation table size",
                first: needed,
                second: boot.fat_bytes(),
            });
        }
        if needed > MAX_TABLE_BYTES {
            return Err(DiskError::Oversized {
                what: "allocation table",
                declared: needed,
                limit: MAX_TABLE_BYTES,
            });
        }
        let mut bytes = vec![0u8; usize::try_from(needed).map_err(|_| DiskError::Truncated)?];
        // With mirroring off, only the active copy is current; otherwise the first is read.
        let copy = u64::from(boot.active_fat.unwrap_or(0));
        source.read_at(boot.fat_offset() + copy * boot.fat_bytes(), &mut bytes)?;
        Ok(Self { kind, bytes })
    }

    /// The table's entry for `cluster`: the next cluster, zero for free, or a mark.
    pub(crate) fn next(&self, cluster: u64) -> u32 {
        let at = |offset: u64| usize::try_from(offset).unwrap_or(usize::MAX);
        let byte = |offset: u64| u32::from(*self.bytes.get(at(offset)).unwrap_or(&0));
        match self.kind {
            FatKind::Fat12 => {
                let offset = cluster + cluster / 2;
                let pair = byte(offset) | byte(offset + 1) << 8;
                if cluster % 2 == 1 {
                    pair >> 4
                } else {
                    pair & 0xFFF
                }
            }
            FatKind::Fat16 => byte(cluster * 2) | byte(cluster * 2 + 1) << 8,
            FatKind::Fat32 => {
                let offset = cluster * 4;
                (byte(offset)
                    | byte(offset + 1) << 8
                    | byte(offset + 2) << 16
                    | byte(offset + 3) << 24)
                    & 0x0FFF_FFFF
            }
        }
    }
}
