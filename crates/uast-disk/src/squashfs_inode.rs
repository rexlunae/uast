//! One inode of a squashfs image.

use serde::{Deserialize, Serialize};

use crate::{SquashfsBlock, SquashfsEntry, SquashfsInodeKind};

/// One inode: what a file, directory, link, device or IPC endpoint is.
///
/// The header every kind shares is here as fields, and what only some kinds carry is optional:
/// a file has data blocks and perhaps a fragment slice, a directory has entries, a link has a
/// target, a device has a number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SquashfsInode {
    /// The inode's number, which directory entries name it by.
    pub number: u32,
    pub kind: SquashfsInodeKind,
    /// Whether the inode was written in the extended form, with wider fields and an xattr index.
    pub extended: bool,
    /// The permission bits, without the type bits.
    pub permissions: u16,
    /// The owner and group, resolved through the id table.
    pub uid: u32,
    pub gid: u32,
    /// When the inode was last modified, in seconds since 1970.
    pub modified: u32,
    pub link_count: u32,
    /// A file's length, a directory listing's length, or a link target's length, in bytes.
    pub bytes: u64,
    /// A file's data blocks, in order.
    pub blocks: Vec<SquashfsBlock>,
    /// The fragment a file's tail is in, and the offset of the tail within it.
    pub fragment: Option<(u32, u32)>,
    /// A directory's entries, in the order the listing stores them.
    pub entries: Vec<SquashfsEntry>,
    /// A directory's parent inode number.
    pub parent: Option<u32>,
    /// A symbolic link's target.
    pub target: Option<String>,
    /// A device's number.
    pub device: Option<u32>,
    /// The index into the xattr table, for an extended inode that has one.
    pub xattr: Option<u32>,
}
