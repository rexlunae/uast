//! A GeoParquet file's footer, as far as geometry goes.

use crate::GeoParquetColumn;
use serde::{Deserialize, Serialize};
use uast_core::Tree;

/// What a GeoParquet footer declares: the specification version, the primary
/// geometry column, each geometry column, the schema's top-level column names
/// and the row count. The row data is not read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeoParquet {
    pub tree: Tree,
    pub version: String,
    pub primary_column: String,
    pub columns: Vec<GeoParquetColumn>,
    pub schema_columns: Vec<String>,
    pub row_count: i64,
    /// Whether the primary column is one of the geometry columns and in the
    /// schema.
    pub primary_column_ok: bool,
}
