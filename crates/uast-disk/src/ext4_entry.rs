//! One name in an ext4 directory.

use serde::{Deserialize, Serialize};

use crate::FileKind;

/// One directory entry: a name and the inode it names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ext4Entry {
    /// The name, which the format stores as bytes; a name that is not UTF-8 is kept lossily.
    pub name: String,
    pub inode: u32,
    /// The kind the entry records, when the volume records kinds in its entries.
    pub kind: Option<FileKind>,
}
