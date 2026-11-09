//! Which horizontal ordinate a CRS writes first.

use serde::{Deserialize, Serialize};

/// The order of a CRS's horizontal axes, as its definition states it.
///
/// This is the classic geospatial bug: EPSG:4326 is officially latitude first,
/// while OGC:CRS84 — the same datum — and GeoJSON are longitude first, and WKT and
/// WKB coordinates carry no axis information at all. A reader states the order a
/// file's numbers are in rather than assume it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AxisOrder {
    /// East first: longitude then latitude, or easting then northing.
    EastNorth,
    /// North first: latitude then longitude, or northing then easting.
    NorthEast,
    /// Geocentric x, y, z, which are neither.
    Geocentric,
    /// A vertical system's single axis.
    Up,
}
