//! A WKB, EWKB or GeoPackage geometry read into a tree and the geometry model.

use serde::{Deserialize, Serialize};
use uast_core::{CrsId, Envelope, Geometry, GeometryIssue, Tree};

/// One binary geometry: its tree, its value, and what it breaks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wkb {
    /// The tree. Every node spans the bytes it was read from; a `Position`'s
    /// children are `Number` leaves over each 8-byte double, whose `value` is the
    /// shortest decimal that reads back as that double.
    pub tree: Tree,
    /// The geometry.
    pub geometry: Geometry,
    /// The SRID an EWKB or GeoPackage header states, when there is one. A
    /// GeoPackage's 0 and -1 are its "undefined" systems.
    pub srid: Option<i32>,
    /// The CRS a positive SRID names, as an EPSG code — the convention both
    /// PostGIS and GeoPackage follow for their own spatial reference tables.
    pub crs: Option<CrsId>,
    /// The envelope a GeoPackage header states.
    pub envelope: Option<Envelope>,
    /// The rules the geometry breaks.
    pub issues: Vec<GeometryIssue>,
}
