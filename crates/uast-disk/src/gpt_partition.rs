//! One partition entry of a GUID table.

use serde::{Deserialize, Serialize};

use crate::{GptPartitionType, Guid};

/// One entry of the GUID table's entry array.
///
/// The entry names a type, an identifier of its own, the first and last sector it
/// claims, a word of attribute flags and a name in UTF-16. The address range is
/// in sectors of the disk's logical size, not in bytes, which is why the table
/// carries the sector count rather than a byte extent.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GptPartition {
    /// Where the entry sits in the array, which is its index in the table.
    pub index: u32,
    /// What the partition is for.
    pub partition_type: GptPartitionType,
    /// The partition's own identifier, which is not its type.
    pub identifier: Guid,
    /// The first sector of the partition.
    pub first_lba: u64,
    /// The last sector of the partition, inclusive.
    pub last_lba: u64,
    /// The attribute flags, whose meanings the type decides.
    pub attributes: u64,
    /// The name the entry carries, already decoded from UTF-16.
    pub name: String,
}

impl GptPartition {
    /// The number of sectors the partition claims.
    pub fn sectors(&self) -> u64 {
        self.last_lba
            .saturating_sub(self.first_lba)
            .saturating_add(1)
    }

    /// The number of bytes the partition claims, given the sector size.
    pub fn bytes(&self, sector_size: u64) -> u64 {
        self.sectors().saturating_mul(sector_size)
    }

    /// Whether the entry claims no sectors, which a used entry never does.
    pub fn is_empty(&self) -> bool {
        self.sectors() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::GptPartition;
    use crate::{GptPartitionType, Guid};

    #[test]
    fn a_partition_counts_its_sectors_inclusively() {
        // Sectors 2048 through 4095 are 2048 sectors, not 2047.
        let partition = GptPartition {
            index: 1,
            partition_type: GptPartitionType::EfiSystem,
            identifier: Guid::NIL,
            first_lba: 2048,
            last_lba: 4095,
            attributes: 0,
            name: "EFI".to_string(),
        };

        assert_eq!(partition.sectors(), 2048);
        assert_eq!(partition.bytes(512), 1_048_576);
        assert!(!partition.is_empty());
    }
}
