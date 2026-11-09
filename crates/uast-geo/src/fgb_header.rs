//! A FlatGeobuf file's header.

use crate::FgbColumn;
use serde::{Deserialize, Serialize};
use uast_core::{CoordinateDimension, CrsId, Envelope, GeometryKind, Tree};

/// What a FlatGeobuf header declares: the dataset's name and extent, the one
/// geometry kind its features share, their dimension, the attribute columns,
/// the feature count, the spatial index's node size, and the CRS.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FgbHeader {
    pub tree: Tree,
    /// The major and patch version from the magic bytes.
    pub version: (u8, u8),
    pub name: Option<String>,
    pub envelope: Option<Envelope>,
    /// The kind, or `None` for "Unknown", which lets features mix kinds.
    pub geometry_kind: Option<GeometryKind>,
    pub dimension: CoordinateDimension,
    pub columns: Vec<FgbColumn>,
    pub features_count: u64,
    /// 0 when the file has no spatial index.
    pub index_node_size: u16,
    pub crs: Option<CrsId>,
    pub crs_wkt: Option<String>,
    pub title: Option<String>,
    pub description: Option<String>,
}
