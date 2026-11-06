//! One contiguous stretch of a FAT chain.

use serde::{Deserialize, Serialize};

/// A stretch of a chain whose clusters are consecutive, and where it is on the volume.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FatRun {
    /// The first cluster of the stretch.
    pub cluster: u32,
    /// How many clusters it covers.
    pub clusters: u32,
    /// Where its bytes begin on the volume.
    pub begin: u64,
    /// Where they end.
    pub end: u64,
}
