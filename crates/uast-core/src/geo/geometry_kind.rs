//! The kinds of geometry the Simple Features model has.

use serde::{Deserialize, Serialize};
use std::fmt;

/// One kind of geometry.
///
/// The first seven are the ones GeoJSON (RFC 7946) can write; the rest are the
/// curves and surfaces ISO 19125 and SQL/MM add, which WKT and WKB carry. Each
/// kind has the number WKB writes for it, which is how every binary format names
/// a geometry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GeometryKind {
    Point,
    LineString,
    Polygon,
    MultiPoint,
    MultiLineString,
    MultiPolygon,
    GeometryCollection,
    /// A curve through arcs, each defined by three positions.
    CircularString,
    /// A curve made of line strings and circular strings joined end to end.
    CompoundCurve,
    /// A polygon whose rings may be curves.
    CurvePolygon,
    MultiCurve,
    MultiSurface,
    /// A surface of polygons that share edges, such as the faces of a building.
    PolyhedralSurface,
    /// A triangulated irregular network: a polyhedral surface of triangles.
    Tin,
    Triangle,
}

impl GeometryKind {
    /// Every kind, in WKB code order.
    pub const ALL: [Self; 15] = [
        Self::Point,
        Self::LineString,
        Self::Polygon,
        Self::MultiPoint,
        Self::MultiLineString,
        Self::MultiPolygon,
        Self::GeometryCollection,
        Self::CircularString,
        Self::CompoundCurve,
        Self::CurvePolygon,
        Self::MultiCurve,
        Self::MultiSurface,
        Self::PolyhedralSurface,
        Self::Tin,
        Self::Triangle,
    ];

    /// The name GeoJSON writes in `type`, and the spec name of the node kind.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Point => "Point",
            Self::LineString => "LineString",
            Self::Polygon => "Polygon",
            Self::MultiPoint => "MultiPoint",
            Self::MultiLineString => "MultiLineString",
            Self::MultiPolygon => "MultiPolygon",
            Self::GeometryCollection => "GeometryCollection",
            Self::CircularString => "CircularString",
            Self::CompoundCurve => "CompoundCurve",
            Self::CurvePolygon => "CurvePolygon",
            Self::MultiCurve => "MultiCurve",
            Self::MultiSurface => "MultiSurface",
            Self::PolyhedralSurface => "PolyhedralSurface",
            Self::Tin => "Tin",
            Self::Triangle => "Triangle",
        }
    }

    /// The kind a name names, exactly as [`GeometryKind::name`] writes it.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// The tag WKT writes: the name in upper case (`MULTIPOLYGON`, `TIN`).
    pub fn wkt_tag(self) -> String {
        self.name().to_ascii_uppercase()
    }

    /// The kind a WKT tag names. WKT keywords ignore case.
    pub fn of_wkt_tag(tag: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.name().eq_ignore_ascii_case(tag))
    }

    /// The two-dimensional WKB type code: 1 for a point through 17 for a triangle.
    pub const fn wkb_code(self) -> u32 {
        match self {
            Self::Point => 1,
            Self::LineString => 2,
            Self::Polygon => 3,
            Self::MultiPoint => 4,
            Self::MultiLineString => 5,
            Self::MultiPolygon => 6,
            Self::GeometryCollection => 7,
            Self::CircularString => 8,
            Self::CompoundCurve => 9,
            Self::CurvePolygon => 10,
            Self::MultiCurve => 11,
            Self::MultiSurface => 12,
            Self::PolyhedralSurface => 15,
            Self::Tin => 16,
            Self::Triangle => 17,
        }
    }

    /// The kind a two-dimensional WKB type code names. Codes 13 and 14 (`Curve`
    /// and `Surface`) are abstract and name no geometry a file can hold.
    pub fn of_wkb_code(code: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.wkb_code() == code)
    }

    /// Whether GeoJSON can write this kind.
    pub const fn is_geojson(self) -> bool {
        self.wkb_code() <= 7
    }

    /// Whether this kind is a collection of other geometries.
    pub const fn is_collection(self) -> bool {
        matches!(
            self,
            Self::MultiPoint
                | Self::MultiLineString
                | Self::MultiPolygon
                | Self::GeometryCollection
                | Self::MultiCurve
                | Self::MultiSurface
                | Self::PolyhedralSurface
                | Self::Tin
        )
    }
}

impl fmt::Display for GeometryKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::GeometryKind;

    #[test]
    fn every_spelling_round_trips() {
        for kind in GeometryKind::ALL {
            assert_eq!(GeometryKind::from_name(kind.name()), Some(kind));
            assert_eq!(GeometryKind::of_wkt_tag(&kind.wkt_tag()), Some(kind));
            assert_eq!(GeometryKind::of_wkb_code(kind.wkb_code()), Some(kind));
        }
        assert_eq!(
            GeometryKind::of_wkt_tag("multiPolygon"),
            Some(GeometryKind::MultiPolygon)
        );
        assert_eq!(GeometryKind::from_name("polygon"), None, "GeoJSON is exact");
    }

    #[test]
    fn the_abstract_codes_name_nothing() {
        assert_eq!(GeometryKind::of_wkb_code(13), None);
        assert_eq!(GeometryKind::of_wkb_code(14), None);
        assert_eq!(GeometryKind::of_wkb_code(0), None);
    }

    #[test]
    fn geojson_writes_the_first_seven() {
        let geojson: Vec<_> = GeometryKind::ALL
            .into_iter()
            .filter(|kind| kind.is_geojson())
            .collect();
        assert_eq!(geojson.len(), 7);
        assert!(!GeometryKind::CircularString.is_geojson());
    }
}
