//! A WKT or EWKT geometry read into a tree and the geometry model.

use serde::{Deserialize, Serialize};
use uast_core::{CrsId, Geometry, GeometryIssue, Tree};

/// One well-known-text geometry: its tree, its value, and what it breaks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wkt {
    /// The lossless tree: every keyword, parenthesis, comma, number and run of
    /// whitespace is a token, under `geo` nodes for the geometries, rings and
    /// positions they spell.
    pub tree: Tree,
    /// The geometry.
    pub geometry: Geometry,
    /// The CRS an EWKT `SRID=n;` prefix names, as an EPSG code. Plain WKT names
    /// none.
    pub crs: Option<CrsId>,
    /// The rules the geometry breaks.
    pub issues: Vec<GeometryIssue>,
}
