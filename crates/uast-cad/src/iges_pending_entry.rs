//! A directory entry while its lines are read.

/// A directory entry being read: where it starts, its first line's sequence
/// number, and its two lines' fields.
pub(crate) struct PendingEntry {
    pub(crate) offset: usize,
    pub(crate) sequence: u64,
    pub(crate) fields: Vec<i64>,
    pub(crate) label: Option<String>,
}
