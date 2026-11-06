//! One inode of an ext4 volume.

use serde::{Deserialize, Serialize};

use crate::{Ext4Entry, Ext4Extent, Ext4Layout, Ext4Mapping, FileKind};

/// One inode: what a file is and where its data is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ext4Inode {
    pub number: u32,
    pub kind: FileKind,
    /// The permission bits, without the type bits.
    pub permissions: u16,
    pub uid: u32,
    pub gid: u32,
    pub size: u64,
    pub links: u16,
    pub flags: u32,
    pub modified: u32,
    pub generation: u32,
    /// How the inode maps its data.
    pub layout: Ext4Layout,
    /// The extent tree, or the runs of a block map, in file order.
    pub mapping: Vec<Ext4Mapping>,
    /// A directory's entries, without `.` and `..`.
    pub entries: Vec<Ext4Entry>,
    /// A symbolic link's target.
    pub target: Option<String>,
    pub checksum: u32,
    /// Whether the checksum is the one the inode gives, when the volume keeps checksums.
    pub checksum_ok: Option<bool>,
}

impl Ext4Inode {
    /// Every run of the file, in file order, whatever depth the tree is.
    pub fn extents(&self) -> Vec<Ext4Extent> {
        self.mapping.iter().flat_map(Ext4Mapping::leaves).collect()
    }
}
