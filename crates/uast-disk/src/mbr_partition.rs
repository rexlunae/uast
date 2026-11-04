//! One of the four records the boot sector holds.

use serde::{Deserialize, Serialize};

use crate::MbrPartitionType;

/// One of the four records a master boot record holds.
///
/// The record gives the partition's type, whether a machine may boot from it, and
/// the sector range it claims. It *also* carries a cylinder–head–sector address,
/// which is not modelled here: no disk made this century needs one, the LBA range
/// is what every tool reads, and the two disagree on large disks — so recording
/// both would record a contradiction rather than a fact.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MbrPartition {
    /// Where the record sits, from 0 to 3.
    pub index: u8,
    /// Whether the record marks the partition bootable.
    pub bootable: bool,
    /// What the partition holds, as the type table names it.
    pub partition_type: MbrPartitionType,
    /// The first sector of the partition.
    pub first_lba: u32,
    /// How many sectors the partition claims.
    pub sectors: u32,
}

impl MbrPartition {
    /// The number of bytes the partition claims, given the sector size.
    pub fn bytes(&self, sector_size: u64) -> u64 {
        u64::from(self.sectors).saturating_mul(sector_size)
    }
}

#[cfg(test)]
mod tests {
    use super::MbrPartition;
    use crate::MbrPartitionType;

    #[test]
    fn a_record_counts_the_bytes_it_claims() {
        // The Linux partition of the disks here: 518,144 sectors of 512 bytes.
        let partition = MbrPartition {
            index: 2,
            bootable: false,
            partition_type: MbrPartitionType::LinuxFilesystem,
            first_lba: 4096,
            sectors: 518_144,
        };

        assert_eq!(partition.bytes(512), 265_289_728);
        assert_eq!(partition.bytes(4096), 2_122_317_824);
    }
}
