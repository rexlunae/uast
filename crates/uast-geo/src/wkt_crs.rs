//! A coordinate reference system in well-known text, read into a tree.

use crate::WktCrsVersion;
use serde::{Deserialize, Serialize};
use uast_core::{AxisOrder, CrsId, CrsKind, Ordinate, Tree};

/// A CRS definition — a shapefile's `.prj`, a GeoPackage's `definition`, a
/// GeoTIFF's citation, PROJ's output — and the facts read from it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WktCrs {
    /// The tree: the outermost element is a `Crs` node, every element inside it
    /// a group with its `keyword`, every quoted text a `String` with its decoded
    /// `value`, every number a `Number`, and every bracket, comma and space a
    /// token, so the text is written back unchanged.
    pub tree: Tree,
    pub version: WktCrsVersion,
    /// The keyword of the outermost element, upper-cased: `GEOGCS`, `PROJCRS`.
    pub keyword: String,
    /// What the system measures, when the keyword says.
    pub kind: Option<CrsKind>,
    /// The name, the outermost element's first text.
    pub name: Option<String>,
    /// The register and code the outermost `AUTHORITY` or `ID` gives.
    pub id: Option<CrsId>,
    /// The order of the axes: as the `AXIS` elements state it, or as WKT 1's
    /// defaults give it when there are none.
    pub axis_order: Option<AxisOrder>,
    /// Whether `AXIS` elements state the order, rather than a default.
    pub axis_order_stated: bool,
    /// Whether the kind agrees with what the register says of `id`, when the
    /// built-in table knows the code.
    pub kind_ok: Option<bool>,
    /// Whether the stated axis order agrees with the register's, when the table
    /// knows the code and `AXIS` elements state an order. A WKT 1 `GEOGCS` for
    /// EPSG:4326 without `AXIS` takes WKT 1's longitude-first default, which is
    /// the familiar disagreement with EPSG's latitude-first order; that is a
    /// default, not a claim, so it is not judged.
    pub axis_order_ok: Option<bool>,
    /// The datum's name.
    pub datum: Option<String>,
    /// The ellipsoid's name, semi-major axis and inverse flattening.
    pub ellipsoid: Option<(String, Ordinate, Ordinate)>,
    /// The projection method's name, for a projected system.
    pub projection: Option<String>,
}
