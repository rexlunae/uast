//! A KML, GPX or GML document read into the geo dialect.

use crate::{GeoXmlFormat, LocatedIssue};
use serde::{Deserialize, Serialize};
use uast_core::{CrsId, Geometry, NodeId, Tree};

/// An XML document whose geometry has been found and read.
///
/// The tree is the lossless XML tree, with the elements that carry geometry
/// re-typed into the `geo` dialect: a KML `Placemark` is a `Feature`, a
/// `Polygon` element a `Geometry(Polygon)`, a ring a `Ring`, a GPX point a
/// `Position`. A re-typed element keeps its XML attributes (`namespace`) and
/// gains `element`, its qualified name, so the XML reading of it is not lost;
/// its tags, text and tokens are untouched.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeoXml {
    pub tree: Tree,
    pub format: GeoXmlFormat,
    /// The format's version as the document states it (`2.2`, `1.1`), when it
    /// does: KML and GML by namespace, GPX by its `version` attribute.
    pub version: Option<String>,
    /// The CRS: CRS84 for KML and GPX, which have no other; for GML, the
    /// `srsName` of the first top-level geometry that has one. A member of a
    /// collection that names its own CRS carries it as a `crs` attribute on
    /// its node, and does not set this.
    pub crs: Option<CrsId>,
    /// Each top-level geometry and its node. A geometry inside another (a
    /// polygon in a `MultiGeometry`) is part of its parent's value.
    pub geometries: Vec<(NodeId, Geometry)>,
    pub issues: Vec<LocatedIssue>,
}
