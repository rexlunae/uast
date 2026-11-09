//! A GeoJSON document read into a tree and the geometry model.

use crate::{GeoJsonVersion, LocatedIssue};
use serde::{Deserialize, Serialize};
use uast_core::{CrsId, Geometry, NodeId, Tree};

/// One GeoJSON document: its tree, the geometries in it, and what it breaks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeoJson {
    /// The lossless tree. JSON's `Object`, `Array` and `Number` nodes are kept
    /// except where a GeoJSON object or a coordinate array is, which are the `geo`
    /// kinds that specialize them.
    pub tree: Tree,
    /// Which GeoJSON this is.
    pub version: GeoJsonVersion,
    /// The coordinate reference system: `OGC:CRS84` for RFC 7946, or what a 2008
    /// document's `crs` member names. `None` when a 2008 document names its CRS
    /// by a link, which this reader does not follow.
    pub crs: Option<CrsId>,
    /// Every geometry, by its node, in document order. A geometry collection is
    /// listed, and so are its members.
    pub geometries: Vec<(NodeId, Geometry)>,
    /// The rules those geometries break, including RFC 7946's winding rule.
    pub issues: Vec<LocatedIssue>,
}
