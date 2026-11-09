//! The kind of shape a shapefile holds.

use serde::{Deserialize, Serialize};
use uast_core::CoordinateDimension;

/// The shape types of the ESRI Shapefile Technical Description (1998), by the
/// code a header or record writes as a little-endian integer.
///
/// A file holds one type; a record is that type or `Null`. The `Z` types carry a
/// height and, optionally, a measure; the `M` types a measure without a height.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ShapeType {
    Null,
    Point,
    PolyLine,
    Polygon,
    MultiPoint,
    PointZ,
    PolyLineZ,
    PolygonZ,
    MultiPointZ,
    PointM,
    PolyLineM,
    PolygonM,
    MultiPointM,
    MultiPatch,
}

impl ShapeType {
    /// Every shape type, in code order.
    pub const ALL: [Self; 14] = [
        Self::Null,
        Self::Point,
        Self::PolyLine,
        Self::Polygon,
        Self::MultiPoint,
        Self::PointZ,
        Self::PolyLineZ,
        Self::PolygonZ,
        Self::MultiPointZ,
        Self::PointM,
        Self::PolyLineM,
        Self::PolygonM,
        Self::MultiPointM,
        Self::MultiPatch,
    ];

    /// The code a file writes.
    pub const fn code(self) -> i32 {
        match self {
            Self::Null => 0,
            Self::Point => 1,
            Self::PolyLine => 3,
            Self::Polygon => 5,
            Self::MultiPoint => 8,
            Self::PointZ => 11,
            Self::PolyLineZ => 13,
            Self::PolygonZ => 15,
            Self::MultiPointZ => 18,
            Self::PointM => 21,
            Self::PolyLineM => 23,
            Self::PolygonM => 25,
            Self::MultiPointM => 28,
            Self::MultiPatch => 31,
        }
    }

    /// The shape type a code names.
    pub fn of_code(code: i32) -> Option<Self> {
        Self::ALL.into_iter().find(|shape| shape.code() == code)
    }

    /// The name the technical description uses.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Null => "Null",
            Self::Point => "Point",
            Self::PolyLine => "PolyLine",
            Self::Polygon => "Polygon",
            Self::MultiPoint => "MultiPoint",
            Self::PointZ => "PointZ",
            Self::PolyLineZ => "PolyLineZ",
            Self::PolygonZ => "PolygonZ",
            Self::MultiPointZ => "MultiPointZ",
            Self::PointM => "PointM",
            Self::PolyLineM => "PolyLineM",
            Self::PolygonM => "PolygonM",
            Self::MultiPointM => "MultiPointM",
            Self::MultiPatch => "MultiPatch",
        }
    }

    /// Whether records carry a height for each position.
    pub const fn has_z(self) -> bool {
        matches!(
            self,
            Self::PointZ | Self::PolyLineZ | Self::PolygonZ | Self::MultiPointZ | Self::MultiPatch
        )
    }

    /// Whether records may carry a measure for each position. For the `Z` types
    /// the measures are optional, and a record says by its length whether it has
    /// them.
    pub const fn has_m(self) -> bool {
        self.has_z()
            || matches!(
                self,
                Self::PointM | Self::PolyLineM | Self::PolygonM | Self::MultiPointM
            )
    }

    /// The dimension the header's bounding box describes: x and y, with z for the
    /// `Z` types. The header's measure range is kept apart, because files without
    /// measures write zeros there.
    pub const fn box_dimension(self) -> CoordinateDimension {
        if self.has_z() {
            CoordinateDimension::Xyz
        } else {
            CoordinateDimension::Xy
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ShapeType;

    #[test]
    fn codes_round_trip() {
        for shape in ShapeType::ALL {
            assert_eq!(ShapeType::of_code(shape.code()), Some(shape));
        }
        assert_eq!(ShapeType::of_code(2), None);
        assert!(ShapeType::PolygonZ.has_z() && ShapeType::PolygonZ.has_m());
        assert!(!ShapeType::PolygonM.has_z() && ShapeType::PolygonM.has_m());
        assert!(!ShapeType::Polygon.has_m());
    }
}
