//! One entry of a FAT directory.

use serde::{Deserialize, Serialize};

use crate::{FatAttributes, FatRun};

/// One directory entry: a file or a directory, under both of its names.
///
/// An entry has an 8.3 **short name** always and a **long name** when one was written, stored
/// as a run of extra entries before it that carry a checksum of the short name. The two names
/// are the same fact twice on purpose, so both are kept, and the checksum says whether the long
/// name still belongs to this entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FatEntry {
    /// The 8.3 name as it reads: `README.TXT`, with the case flags applied.
    pub short_name: String,
    /// The long name, when the entry has one.
    pub long_name: Option<String>,
    /// Whether the long name's checksum matches the short name it is attached to.
    pub long_name_ok: Option<bool>,
    pub attributes: FatAttributes,
    pub first_cluster: u32,
    /// The file's length; zero for a directory.
    pub bytes: u32,
    /// When it was last written, as the format's date and time words.
    pub modified_date: u16,
    pub modified_time: u16,
    /// The chain, in chain order.
    pub runs: Vec<FatRun>,
    /// Whether the chain ends where it should: at an end mark, without a loop, a free or bad
    /// cluster, or a cluster past the volume, and — for a file — after as many clusters as its
    /// length needs.
    pub chain_ok: bool,
    /// For a directory, what it holds.
    pub children: Vec<FatEntry>,
}

impl FatEntry {
    /// The name a reader sees: the long one when it still belongs to this entry, as its
    /// checksum says; otherwise the short one, which is what a system that checks shows.
    pub fn name(&self) -> &str {
        match (&self.long_name, self.long_name_ok) {
            (Some(long), Some(true)) => long,
            _ => &self.short_name,
        }
    }

    /// Whether the entry is a directory.
    pub fn is_directory(&self) -> bool {
        self.attributes.has(FatAttributes::DIRECTORY)
    }

    /// How many clusters the chain holds.
    pub fn clusters(&self) -> u64 {
        self.runs.iter().map(|run| u64::from(run.clusters)).sum()
    }
}
