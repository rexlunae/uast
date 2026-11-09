//! The geometry model the geospatial formats share: the OGC Simple Features
//! model (ISO 19125) with the SQL/MM curve and surface additions.
//!
//! GeoJSON, WKT, WKB, a shapefile, KML and GML are spellings of this one model,
//! so a reader of any of them builds the same [`Geometry`] value, and the tree it
//! builds uses the same `geo` dialect node kinds ([`GeoNode`](crate::GeoNode)).

mod coordinate_dimension;
mod envelope;
mod geometry;
mod geometry_issue;
mod geometry_kind;
mod ordinate;
mod position;
mod ring_orientation;

pub use coordinate_dimension::CoordinateDimension;
pub use envelope::Envelope;
pub use geometry::Geometry;
pub use geometry_issue::GeometryIssue;
pub use geometry_kind::GeometryKind;
pub use ordinate::Ordinate;
pub use position::Position;
pub use ring_orientation::RingOrientation;
