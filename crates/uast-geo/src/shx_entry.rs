//! One entry of a `.shx` index.

use serde::{Deserialize, Serialize};

/// Where the index says a record is, both in 16-bit words as the file writes them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ShxEntry {
    /// The record header's offset from the start of the `.shp`, in words.
    pub offset: u32,
    /// The record's content length, in words.
    pub content_length: u32,
}
