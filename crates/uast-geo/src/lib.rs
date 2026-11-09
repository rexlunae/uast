//! Geospatial formats read into the shared geometry model and the `geo` dialect.
//!
//! Each reader builds two things from one file: a lossless tree whose geometry
//! nodes are [`GeoNode`](uast_core::GeoNode) kinds, and the typed
//! [`Geometry`](uast_core::Geometry) values those nodes hold, with the claims the
//! file makes about them checked and kept beside the claims.

mod dbf;
mod dbf_encoding;
mod dbf_field;
mod dbf_field_type;
mod dbf_parser;
mod dbf_record;
mod geojson;
mod geojson_error;
mod geojson_parser;
mod geojson_reader;
mod geojson_version;
mod index_mismatch;
mod located_issue;
mod shape_type;
mod shapefile_error;
mod shp;
mod shp_parser;
mod shp_reader;
mod shp_record;
mod shx;
mod shx_entry;
mod wkb;
mod wkb_error;
mod wkb_parser;
mod wkb_reader;
mod wkb_write_error;
mod wkb_writer;
mod wkt;
mod wkt_crs;
mod wkt_crs_error;
mod wkt_crs_parser;
mod wkt_crs_reader;
mod wkt_crs_version;
mod wkt_error;
mod wkt_lexeme;
mod wkt_parser;
mod wkt_reader;
mod wkt_write_error;
mod wkt_writer;

pub use dbf::Dbf;
pub use dbf_encoding::DbfEncoding;
pub use dbf_field::DbfField;
pub use dbf_field_type::DbfFieldType;
pub use dbf_parser::DbfParser;
pub use dbf_record::DbfRecord;
pub use geojson::GeoJson;
pub use geojson_error::GeoJsonError;
pub use geojson_parser::GeoJsonParser;
pub use geojson_version::GeoJsonVersion;
pub use index_mismatch::IndexMismatch;
pub use located_issue::LocatedIssue;
pub use shape_type::ShapeType;
pub use shapefile_error::ShapefileError;
pub use shp::Shp;
pub use shp_parser::ShpParser;
pub use shp_record::ShpRecord;
pub use shx::Shx;
pub use shx_entry::ShxEntry;
pub use wkb::Wkb;
pub use wkb_error::WkbError;
pub use wkb_parser::WkbParser;
pub use wkb_write_error::WkbWriteError;
pub use wkb_writer::WkbWriter;
pub use wkt::Wkt;
pub use wkt_crs::WktCrs;
pub use wkt_crs_error::WktCrsError;
pub use wkt_crs_parser::WktCrsParser;
pub use wkt_crs_version::WktCrsVersion;
pub use wkt_error::WktError;
pub use wkt_parser::WktParser;
pub use wkt_write_error::WktWriteError;
pub use wkt_writer::WktWriter;
