//! One entry of a TIFF image file directory.

use crate::TiffFieldType;
use serde::{Deserialize, Serialize};
use uast_core::{NodeId, Ordinate};

/// A tag, its type, and its values.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TiffEntry {
    /// The entry's node in the directory.
    pub node: NodeId,
    pub tag: u16,
    /// The values' type; `None` for a type code TIFF does not define, which
    /// the entry's node keeps.
    pub field_type: Option<TiffFieldType>,
    pub count: u64,
    /// The values as numbers — a rational as its quotient — for numeric types
    /// with at most [`TiffEntry::VALUE_LIMIT`] values. Empty otherwise.
    pub numbers: Vec<Ordinate>,
    /// The text, for an `Ascii` entry: its NUL-separated strings joined by `|`
    /// as GeoTIFF writes them, without the final NUL.
    pub text: Option<String>,
}

impl TiffEntry {
    /// How many numbers an entry may have before they are left unread: a tiled
    /// image's offsets can run to millions, and the georeferencing never does.
    pub const VALUE_LIMIT: u64 = 4096;
}
