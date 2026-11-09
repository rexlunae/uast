//! How a GeoParquet column stores its geometries.

use serde::{Deserialize, Serialize};
use uast_core::GeometryKind;

/// A GeoParquet column's `encoding`: well-known binary, or since 1.1 one of the
/// native GeoArrow layouts, which each hold one geometry kind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum GeoParquetEncoding {
    Wkb,
    /// `point`, `linestring`, `polygon`, `multipoint`, `multilinestring` or
    /// `multipolygon`.
    Native(GeometryKind),
    /// A name the specification does not define, as written.
    Other(String),
}

impl GeoParquetEncoding {
    /// The encoding a metadata `encoding` value names.
    pub fn of_name(name: &str) -> Self {
        if name == "WKB" {
            return Self::Wkb;
        }
        let native = [
            GeometryKind::Point,
            GeometryKind::LineString,
            GeometryKind::Polygon,
            GeometryKind::MultiPoint,
            GeometryKind::MultiLineString,
            GeometryKind::MultiPolygon,
        ]
        .into_iter()
        .find(|kind| kind.name().to_ascii_lowercase() == name);
        match native {
            Some(kind) => Self::Native(kind),
            None => Self::Other(name.to_string()),
        }
    }

    /// The name as the metadata writes it.
    pub fn name(&self) -> String {
        match self {
            Self::Wkb => "WKB".to_string(),
            Self::Native(kind) => kind.name().to_ascii_lowercase(),
            Self::Other(name) => name.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::GeoParquetEncoding;
    use uast_core::GeometryKind;

    #[test]
    fn names_round_trip() {
        for name in ["WKB", "point", "multilinestring", "geoarrow.box"] {
            assert_eq!(GeoParquetEncoding::of_name(name).name(), name);
        }
        assert_eq!(
            GeoParquetEncoding::of_name("polygon"),
            GeoParquetEncoding::Native(GeometryKind::Polygon)
        );
        assert!(matches!(
            GeoParquetEncoding::of_name("wkb"),
            GeoParquetEncoding::Other(_)
        ));
    }
}
