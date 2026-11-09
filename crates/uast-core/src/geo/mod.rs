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
mod geometry;
mod geometry_issue;
mod geometry_kind;
mod ordinate;
mod position;
mod ring_orientation;

pub use axis_order::AxisOrder;
pub use coordinate_dimension::CoordinateDimension;
pub use crs_authority::CrsAuthority;
pub use crs_id::CrsId;
pub use crs_info::CrsInfo;
pub use crs_kind::CrsKind;
pub use envelope::Envelope;
pub use geometry::Geometry;
pub use geometry_issue::GeometryIssue;
pub use geometry_kind::GeometryKind;
pub use ordinate::Ordinate;
pub use position::Position;
pub use ring_orientation::RingOrientation;
