//! How an inode says where its data is.

use serde::{Deserialize, Serialize};

/// The way an inode maps its data, which is one of five and decided by its flags and kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Ext4Layout {
    /// An extent tree rooted in the inode, `depth` levels deep.
    Extents { depth: u16 },
    /// The ext2/ext3 block map: twelve direct blocks and three levels of indirect ones.
    Blocks,
    /// The data is inside the inode and its extended attributes.
    Inline,
    /// A symbolic link short enough that its target is stored where the map would be.
    FastSymlink,
    /// A device, FIFO or socket: no data at all.
    None,
}

impl Ext4Layout {
    /// The canonical name, which is the text the tree carries.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Extents { .. } => "extents",
            Self::Blocks => "blocks",
            Self::Inline => "inline",
            Self::FastSymlink => "fast_symlink",
            Self::None => "none",
        }
    }
}
