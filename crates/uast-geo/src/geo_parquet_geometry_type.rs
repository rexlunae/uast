//! One entry of a GeoParquet column's `geometry_types`.

use serde::{Deserialize, Serialize};
use uast_core::GeometryKind;

/// A geometry type a column declares it holds: a GeoJSON kind, with or without
/// Z, written `"Polygon"` or `"Polygon Z"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct GeoParquetGeometryType {
    pub kind: GeometryKind,
    pub z: bool,
}

impl GeoParquetGeometryType {
    /// The type an entry names.
    pub fn of_name(name: &str) -> Option<Self> {
        let (kind, z) = match name.strip_suffix(" Z") {
            Some(kind) => (kind, true),
            None => (name, false),
        };
        // The kind's own spelling, so that `"point"` is not taken for `"Point"`.
        let parsed = GeometryKind::from_name(kind).filter(|parsed| parsed.is_geojson())?;
        (parsed.name() == kind).then_some(Self { kind: parsed, z })
    }

    /// The entry as the metadata writes it.
    pub fn name(self) -> String {
        if self.z {
            format!("{} Z", self.kind.name())
        } else {
            self.kind.name().to_string()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::GeoParquetGeometryType;
    use uast_core::GeometryKind;

    #[test]
    fn entries_round_trip() {
        for name in ["Point", "Polygon Z", "GeometryCollection"] {
            assert_eq!(GeoParquetGeometryType::of_name(name).unwrap().name(), name);
        }
        assert_eq!(
            GeoParquetGeometryType::of_name("MultiLineString Z"),
            Some(GeoParquetGeometryType {
                kind: GeometryKind::MultiLineString,
                z: true
            })
        );
        for bad in ["point", "Polygon M", "Triangle", ""] {
            assert_eq!(GeoParquetGeometryType::of_name(bad), None, "{bad}");
        }
    }
}
