//! Writing a geometry as well-known text.

use serde::{Deserialize, Serialize};
use uast_core::{Geometry, Position};

/// Writes a [`Geometry`] as ISO well-known text: the tag, the dimension keyword
/// when there is a height or a measure (`POINT Z`), and each ordinate as the
/// shortest decimal that reads back as the same double, so reading the text back
/// gives the same geometry.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WktWriter;

impl WktWriter {
    /// The geometry as WKT.
    pub fn write(geometry: &Geometry) -> String {
        let mut out = String::new();
        write_tagged(geometry, &mut out);
        out
    }
}

fn write_tagged(geometry: &Geometry, out: &mut String) {
    out.push_str(&geometry.kind().wkt_tag());
    if let Some(keyword) = geometry.dimension().and_then(|d| d.wkt_keyword()) {
        out.push(' ');
        out.push_str(keyword);
    }
    out.push(' ');
    if geometry.is_empty() && !has_members(geometry) {
        out.push_str("EMPTY");
        return;
    }
    write_body(geometry, out);
}

/// Whether a geometry has members even though it has no positions: a collection
/// of empty geometries is written with its members, not as `EMPTY`.
fn has_members(geometry: &Geometry) -> bool {
    match geometry {
        Geometry::GeometryCollection(parts)
        | Geometry::CompoundCurve(parts)
        | Geometry::CurvePolygon(parts)
        | Geometry::MultiCurve(parts)
        | Geometry::MultiSurface(parts) => !parts.is_empty(),
        Geometry::Polygon(rings) | Geometry::MultiLineString(rings) | Geometry::Triangle(rings) => {
            !rings.is_empty()
        }
        Geometry::MultiPolygon(polygons)
        | Geometry::PolyhedralSurface(polygons)
        | Geometry::Tin(polygons) => !polygons.is_empty(),
        _ => false,
    }
}

fn write_body(geometry: &Geometry, out: &mut String) {
    match geometry {
        Geometry::Point(point) => {
            out.push('(');
            if let Some(point) = point {
                write_position(point, out);
            }
            out.push(')');
        }
        Geometry::LineString(line)
        | Geometry::CircularString(line)
        | Geometry::MultiPoint(line) => write_line(line, out),
        Geometry::Polygon(rings) | Geometry::MultiLineString(rings) | Geometry::Triangle(rings) => {
            write_list(rings, out, |ring, out| write_line(ring, out))
        }
        Geometry::MultiPolygon(polygons)
        | Geometry::PolyhedralSurface(polygons)
        | Geometry::Tin(polygons) => write_list(polygons, out, |rings, out| {
            write_list(rings, out, |ring, out| write_line(ring, out))
        }),
        Geometry::GeometryCollection(parts) => write_list(parts, out, write_tagged),
        // In curve collections an untagged member is a line string (or, in a
        // surface collection, a polygon), and every other kind is tagged.
        Geometry::CompoundCurve(parts)
        | Geometry::CurvePolygon(parts)
        | Geometry::MultiCurve(parts) => write_list(parts, out, |part, out| match part {
            Geometry::LineString(line) => write_line(line, out),
            other => write_tagged(other, out),
        }),
        Geometry::MultiSurface(parts) => write_list(parts, out, |part, out| match part {
            Geometry::Polygon(rings) => write_list(rings, out, |ring, out| write_line(ring, out)),
            other => write_tagged(other, out),
        }),
    }
}

fn write_list<T>(items: &[T], out: &mut String, mut item: impl FnMut(&T, &mut String)) {
    if items.is_empty() {
        out.push_str("EMPTY");
        return;
    }
    out.push('(');
    for (index, value) in items.iter().enumerate() {
        if index > 0 {
            out.push_str(", ");
        }
        item(value, out);
    }
    out.push(')');
}

fn write_line(line: &[Position], out: &mut String) {
    write_list(line, out, write_position);
}

fn write_position(position: &Position, out: &mut String) {
    for (index, ordinate) in position.ordinates().enumerate() {
        if index > 0 {
            out.push(' ');
        }
        out.push_str(&ordinate.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::WktWriter;
    use uast_core::{Geometry, Position};

    #[test]
    fn geometries_are_written_as_iso_wkt() {
        assert_eq!(
            WktWriter::write(&Geometry::Point(Some(Position::xy(1.0, 2.5)))),
            "POINT (1 2.5)"
        );
        assert_eq!(
            WktWriter::write(&Geometry::LineString(vec![
                Position::xyz(0.0, 0.0, 1.0),
                Position::xyz(1.0, 1.0, 2.0)
            ])),
            "LINESTRING Z (0 0 1, 1 1 2)"
        );
        assert_eq!(WktWriter::write(&Geometry::Point(None)), "POINT EMPTY");
        assert_eq!(
            WktWriter::write(&Geometry::GeometryCollection(vec![
                Geometry::Point(None),
                Geometry::Point(Some(Position::xym(1.0, 2.0, 3.0)))
            ])),
            "GEOMETRYCOLLECTION M (POINT EMPTY, POINT M (1 2 3))"
        );
    }
}
