//! One record of a `.shp` file.

use serde::{Deserialize, Serialize};
use uast_core::{Geometry, NodeId};

/// One record: where it is, what it says it is, and the geometry it holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShpRecord {
    /// The record's `Feature` node.
    pub node: NodeId,
    /// The record number it states, which should count from 1.
    pub number: i32,
    /// The byte offset of the record header.
    pub offset: usize,
    /// The content length it states, in 16-bit words, as the index repeats it.
    pub content_length: u32,
    /// The geometry, or `None` for a `Null` shape.
    pub geometry: Option<Geometry>,
}
