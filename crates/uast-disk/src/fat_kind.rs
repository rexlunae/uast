//! Which of the three FAT widths a volume is.

use serde::{Deserialize, Serialize};

/// The width of a volume's allocation table entries.
///
/// The width is not what the boot sector's type string says: Microsoft's rule is that it
/// follows from the cluster count alone, and the string is a label. So the kind is computed,
/// and the label is kept beside it as a claim.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FatKind {
    Fat12,
    Fat16,
    Fat32,
}

impl FatKind {
    /// The kind a count of data clusters makes a volume.
    pub const fn of_clusters(clusters: u64) -> Self {
        if clusters < 4085 {
            Self::Fat12
        } else if clusters < 65_525 {
            Self::Fat16
        } else {
            Self::Fat32
        }
    }

    /// The canonical name, which is the text the tree carries.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Fat12 => "fat12",
            Self::Fat16 => "fat16",
            Self::Fat32 => "fat32",
        }
    }

    /// The type string a boot sector writes for this kind, without its padding.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Fat12 => "FAT12",
            Self::Fat16 => "FAT16",
            Self::Fat32 => "FAT32",
        }
    }

    /// The smallest entry value that ends a chain.
    pub const fn end_of_chain(self) -> u32 {
        match self {
            Self::Fat12 => 0xFF8,
            Self::Fat16 => 0xFFF8,
            Self::Fat32 => 0x0FFF_FFF8,
        }
    }

    /// The entry value that marks a bad cluster.
    pub const fn bad(self) -> u32 {
        self.end_of_chain() - 1
    }
}

#[cfg(test)]
mod tests {
    use super::FatKind;

    #[test]
    fn the_width_follows_from_the_cluster_count() {
        assert_eq!(FatKind::of_clusters(4084), FatKind::Fat12);
        assert_eq!(FatKind::of_clusters(4085), FatKind::Fat16);
        assert_eq!(FatKind::of_clusters(65_524), FatKind::Fat16);
        assert_eq!(FatKind::of_clusters(65_525), FatKind::Fat32);
        assert_eq!(FatKind::Fat16.end_of_chain(), 0xFFF8);
        assert_eq!(FatKind::Fat32.bad(), 0x0FFF_FFF7);
        assert_eq!(FatKind::Fat12.label(), "FAT12");
    }
}
