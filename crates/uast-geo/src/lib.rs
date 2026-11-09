//! Geospatial formats read into the shared geometry model and the `geo` dialect.
//!
//! Each reader builds two things from one file: a lossless tree whose geometry
//! nodes are [`GeoNode`](uast_core::GeoNode) kinds, and the typed
//! [`Geometry`](uast_core::Geometry) values those nodes hold, with the claims the
//! file makes about them checked and kept beside the claims.

mod geojson;
mod geojson_error;
mod geojson_parser;
mod geojson_reader;
mod geojson_version;
mod located_issue;

pub use geojson::GeoJson;
pub use geojson_error::GeoJsonError;
pub use geojson_parser::GeoJsonParser;
pub use geojson_version::GeoJsonVersion;
pub use located_issue::LocatedIssue;
