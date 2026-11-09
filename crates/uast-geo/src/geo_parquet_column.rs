//! One geometry column a GeoParquet file declares.

use crate::GeoParquetEncoding;
use serde::{Deserialize, Serialize};
use uast_core::{CrsId, Envelope};

/// A column the `geo` metadata describes: how it is encoded, the geometry
/// types it holds as written (`"Point"`, `"Polygon Z"`), its CRS and extent,
/// and whether the file's schema has a column of that name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeoParquetColumn {
    pub name: String,
    pub encoding: GeoParquetEncoding,
    pub geometry_types: Vec<String>,
    /// OGC:CRS84 when the metadata says nothing; `None` when it says `null`
    /// (an unknown CRS) or gives PROJJSON with no `id` to name it by.
    pub crs: Option<CrsId>,
    pub bbox: Option<Envelope>,
    /// `spherical` when edges are great-circle arcs; planar when absent.
    pub edges: Option<String>,
    pub in_schema: bool,
}
