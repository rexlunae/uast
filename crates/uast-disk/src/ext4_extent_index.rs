//! An interior entry of an extent tree.

use serde::{Deserialize, Serialize};

use crate::Ext4Mapping;

/// An interior entry of an extent tree: from file block `logical` on, the mapping is in the
/// tree block at `block`, one level further down.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ext4ExtentIndex {
    /// The first file block the subtree covers.
    pub logical: u32,
    /// The volume block holding the next level.
    pub block: u64,
    /// The depth that block declares: zero for a block of leaves.
    pub depth: u16,
    /// Whether that block's checksum is the one its bytes give, when the volume keeps checksums.
    pub checksum_ok: Option<bool>,
    /// The next level.
    pub children: Vec<Ext4Mapping>,
}
