//! One run of a file mapped onto the volume.

use serde::{Deserialize, Serialize};

/// A leaf of an extent tree: `length` blocks of the file from `logical`, stored from `physical`.
///
/// An extent may be **uninitialized** — allocated but never written — in which case its blocks
/// read as zeros whatever is on the volume there. A block-mapped inode's runs are the same fact
/// written the old way, so they are read into the same type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ext4Extent {
    /// The first file block the run covers.
    pub logical: u32,
    /// The volume block it starts at.
    pub physical: u64,
    /// How many blocks it covers.
    pub length: u32,
    /// Whether the blocks hold what was written, rather than reading as zeros.
    pub initialized: bool,
}

impl Ext4Extent {
    /// The volume block that holds file block `block`, when this run covers it.
    pub fn physical_of(&self, block: u64) -> Option<u64> {
        let first = u64::from(self.logical);
        (first..first + u64::from(self.length))
            .contains(&block)
            .then(|| self.physical + (block - first))
    }
}

#[cfg(test)]
mod tests {
    use super::Ext4Extent;

    #[test]
    fn a_run_maps_the_blocks_it_covers() {
        let run = Ext4Extent {
            logical: 10,
            physical: 1000,
            length: 4,
            initialized: true,
        };
        assert_eq!(run.physical_of(10), Some(1000));
        assert_eq!(run.physical_of(13), Some(1003));
        assert_eq!(run.physical_of(14), None);
        assert_eq!(run.physical_of(9), None);
    }
}
