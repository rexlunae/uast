//! One geometry column a GeoParquet file declares.

use crate::{GeoParquetEdges, GeoParquetEncoding, GeoParquetGeometryType};
use serde::{Deserialize, Serialize};
use uast_core::{CrsId, Envelope};

/// A column the `geo` metadata describes: how it is encoded, the geometry
/// types it holds, its CRS and extent, how its edges run, and whether the
/// file's schema has a column of that name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeoParquetColumn {
    pub name: String,
    pub encoding: GeoParquetEncoding,
    /// The declared types an entry names; empty means any type.
    pub geometry_types: Vec<GeoParquetGeometryType>,
    /// Whether every `geometry_types` entry names a type.
    pub geometry_types_ok: bool,
    /// OGC:CRS84 when the metadata says nothing; `None` when it says `null`
    /// (an unknown CRS) or gives PROJJSON with no `id` to name it by.
    pub crs: Option<CrsId>,
    pub bbox: Option<Envelope>,
    /// Planar when the metadata says nothing.
    pub edges: GeoParquetEdges,
    pub in_schema: bool,
}
