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
mod wkb;
mod wkb_error;
mod wkb_parser;
mod wkb_reader;
mod wkb_write_error;
mod wkb_writer;
mod wkt;
mod wkt_error;
mod wkt_lexeme;
mod wkt_parser;
mod wkt_reader;
mod wkt_write_error;
mod wkt_writer;

pub use geojson::GeoJson;
pub use geojson_error::GeoJsonError;
pub use geojson_parser::GeoJsonParser;
pub use geojson_version::GeoJsonVersion;
pub use located_issue::LocatedIssue;
pub use wkb::Wkb;
pub use wkb_error::WkbError;
pub use wkb_parser::WkbParser;
pub use wkb_write_error::WkbWriteError;
pub use wkb_writer::WkbWriter;
pub use wkt::Wkt;
pub use wkt_error::WktError;
pub use wkt_parser::WktParser;
pub use wkt_write_error::WktWriteError;
pub use wkt_writer::WktWriter;
