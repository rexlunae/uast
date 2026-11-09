//! The geometry model the geospatial formats share: the OGC Simple Features
//! model (ISO 19125) with the SQL/MM curve and surface additions.
//!
//! GeoJSON, WKT, WKB, a shapefile, KML and GML are spellings of this one model,
//! so a reader of any of them builds the same [`Geometry`] value, and the tree it
//! builds uses the same `geo` dialect node kinds ([`GeoNode`](crate::GeoNode)).

mod axis_order;
mod coordinate_dimension;
mod crs_authority;
mod crs_id;
mod crs_info;
mod crs_kind;
mod envelope;
mod geohash;
mod geometry;
mod geometry_issue;
mod geometry_kind;
mod h3_index;
mod mgrs;
mod ordinate;
mod plus_code;
mod position;
mod ring_orientation;
mod s2_cell_id;
mod utm;
mod utm_series;

pub use axis_order::AxisOrder;
pub use coordinate_dimension::CoordinateDimension;
pub use crs_authority::CrsAuthority;
pub use crs_id::CrsId;
pub use crs_info::CrsInfo;
pub use crs_kind::CrsKind;
pub use envelope::Envelope;
pub use geohash::Geohash;
pub use geometry::Geometry;
pub use geometry_issue::GeometryIssue;
pub use geometry_kind::GeometryKind;
pub use h3_index::H3Index;
pub use mgrs::Mgrs;
pub use ordinate::Ordinate;
pub use plus_code::PlusCode;
pub use position::Position;
pub use ring_orientation::RingOrientation;
pub use s2_cell_id::S2CellId;
pub use utm::Utm;
