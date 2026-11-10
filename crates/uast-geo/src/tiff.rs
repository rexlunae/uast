//! A TIFF file's structure read into a tree.

use crate::TiffDirectory;
use serde::{Deserialize, Serialize};
use uast_core::{ByteOrder, Tree};

/// A TIFF or BigTIFF file's header and image file directories. The pixels are
/// not read: the strips and tiles are where the offsets point, and stay bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tiff {
    /// The tree: the header, each directory with its entries, and each entry's
    /// values where they lie, each a node over its own bytes.
    pub tree: Tree,
    pub byte_order: ByteOrder,
    /// Whether this is BigTIFF, with eight-byte offsets.
    pub big: bool,
    pub directories: Vec<TiffDirectory>,
}
