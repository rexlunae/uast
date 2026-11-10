//! What projecting a squashfs image into an archive carries from one directory to the next.

use std::collections::{HashMap, HashSet};

use crate::disk_source::Source;

/// The state of one archive walk: the image, each fragment block decompressed so far (many
/// small files share one), the directory inodes already entered, each inode number's position
/// in the image's inode list, and the file bytes and entries loaded so far.
pub(crate) struct SquashfsArchiveWalk<'a, R> {
    pub(crate) source: &'a mut Source<R>,
    pub(crate) fragments: HashMap<u32, Vec<u8>>,
    pub(crate) entered: HashSet<u32>,
    pub(crate) index: HashMap<u32, usize>,
    pub(crate) bytes: u64,
    pub(crate) entries: usize,
}
