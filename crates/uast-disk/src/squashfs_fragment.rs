//! One fragment block of a squashfs image.

use serde::{Deserialize, Serialize};

use crate::SquashfsBlock;

/// One fragment block: a block that packs the tails of several small files together.
///
/// A file smaller than a block, or the last partial block of a larger one, is stored as a slice
/// of a fragment block rather than in a block of its own; the inode names the fragment and the
/// offset of its slice within the fragment once decompressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SquashfsFragment {
    /// The fragment's place in the fragment table.
    pub index: u32,
    /// Where it is and how it is stored, read from the same size word a data block has.
    pub block: SquashfsBlock,
}
