//! One name in a squashfs directory.

use serde::{Deserialize, Serialize};

use crate::SquashfsInodeKind;

/// One entry of a directory listing: a name, and the inode it names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SquashfsEntry {
    /// The name, which the format stores as bytes; a name that is not UTF-8 is kept lossily.
    pub name: String,
    /// The number of the inode it names.
    pub inode: u32,
    /// The kind the entry says the inode is, which the inode itself also says.
    pub kind: SquashfsInodeKind,
    /// Where that inode is, as a metadata reference into the inode table.
    pub inode_ref: u64,
}
