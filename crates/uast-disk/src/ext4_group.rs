//! One block group's descriptor.

use serde::{Deserialize, Serialize};

/// What one block group's descriptor says: where its bitmaps and inode table are, and how much
/// of it is free.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ext4Group {
    pub index: u32,
    pub block_bitmap: u64,
    pub inode_bitmap: u64,
    pub inode_table: u64,
    pub free_blocks: u32,
    pub free_inodes: u32,
    pub used_directories: u32,
    pub flags: u16,
    pub checksum: u16,
    /// Whether the checksum is the one the descriptor gives, when the volume keeps checksums.
    pub checksum_ok: Option<bool>,
}
