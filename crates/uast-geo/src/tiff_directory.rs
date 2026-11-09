//! One TIFF image file directory.

use crate::TiffEntry;
use serde::{Deserialize, Serialize};
use uast_core::NodeId;

/// An IFD: one image's tags.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TiffDirectory {
    pub node: NodeId,
    /// Where the directory starts.
    pub offset: u64,
    pub entries: Vec<TiffEntry>,
}

impl TiffDirectory {
    /// The entry for a tag.
    pub fn entry(&self, tag: u16) -> Option<&TiffEntry> {
        self.entries.iter().find(|entry| entry.tag == tag)
    }

    /// A tag's first value as a whole number.
    pub fn number(&self, tag: u16) -> Option<u64> {
        let value = self.entry(tag)?.numbers.first()?.value();
        (value >= 0.0 && value.fract() == 0.0).then_some(value as u64)
    }
}
