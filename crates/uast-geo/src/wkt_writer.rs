//! Writing a geometry as well-known text.

use crate::WktWriteError;
use serde::{Deserialize, Serialize};
use uast_core::{CoordinateDimension, Geometry, Position};

/// Writes a [`Geometry`] as ISO well-known text: the tag, the dimension keyword
/// when there is a height or a measure (`POINT Z`), and each ordinate as the
/// shortest decimal that reads back as the same double, so reading the text back
/// gives the same geometry.
///
/// A collection whose members differ in dimension is written without a keyword
/// of its own and with every member tagged, so each member declares its own.
/// A geometry WKT cannot spell — a NaN or infinite ordinate, or one line whose
/// positions differ in dimension — is refused rather than written in a form
/// that would not read back.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WktWriter;

impl WktWriter {
    /// The geometry as WKT.
    pub fn write(geometry: &Geometry) -> Result<String, WktWriteError> {
        if geometry
            .positions()
            .iter()
            .any(|position| position.ordinates().any(|o| !o.value().is_finite()))
        {
            return Err(WktWriteError::NotFinite);
        }
        let mut out = String::new();
        write_tagged(geometry, &mut out)?;
        Ok(out)
    }
}

/// The one dimension every position has, `Ok(None)` when there are none, or
/// `Err` when they differ.
fn uniform(geometry: &Geometry) -> Result<Option<CoordinateDimension>, WktWriteError> {
    let mut dimensions = geometry.positions().into_iter().map(Position::dimension);
    let Some(first) = dimensions.next() else {
        return Ok(None);
    };
    if dimensions.all(|dimension| dimension == first) {
        Ok(Some(first))
    } else {
        Err(WktWriteError::MixedDimensions)
    }
}

/// The members of a collection whose members are geometries of their own.
fn members(geometry: &Geometry) -> Option<&[Geometry]> {
    match geometry {
        Geometry::GeometryCollection(parts)
        | Geometry::CompoundCurve(parts)
        | Geometry::CurvePolygon(parts)
        | Geometry::MultiCurve(parts)
        | Geometry::MultiSurface(parts) => Some(parts),
        _ => None,
    }
}

fn write_tagged(geometry: &Geometry, out: &mut String) -> Result<(), WktWriteError> {
    out.push_str(&geometry.kind().wkt_tag());
    // A mixed collection declares nothing, and its members declare themselves.
    let dimension = match (uniform(geometry), members(geometry)) {
        (Ok(dimension), _) => dimension,
        (Err(_), Some(_)) => None,
        (Err(error), None) => return Err(error),
    };
    let mixed = dimension.is_none() && !geometry.is_empty();
    if let Some(keyword) = dimension.and_then(|d| d.wkt_keyword()) {
        out.push(' ');
        out.push_str(keyword);
    }
    out.push(' ');
    if geometry.is_empty() && !has_members(geometry) {
        out.push_str("EMPTY");
        return Ok(());
    }
    write_body(geometry, mixed, out)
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

/// The body after the tag. `mixed` says the collection declared no dimension
/// because its members differ, so members that are usually untagged are tagged.
fn write_body(geometry: &Geometry, mixed: bool, out: &mut String) -> Result<(), WktWriteError> {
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
            write_list(rings, out, |ring, out| {
                write_line(ring, out);
                Ok(())
            })?
        }
        Geometry::MultiPolygon(polygons)
        | Geometry::PolyhedralSurface(polygons)
        | Geometry::Tin(polygons) => write_list(polygons, out, |rings, out| {
            write_list(rings, out, |ring, out| {
                write_line(ring, out);
                Ok(())
            })
        })?,
        Geometry::GeometryCollection(parts) => write_list(parts, out, write_tagged)?,
        // In curve collections an untagged member is a line string (or, in a
        // surface collection, a polygon), and every other kind is tagged.
        Geometry::CompoundCurve(parts)
        | Geometry::CurvePolygon(parts)
        | Geometry::MultiCurve(parts) => write_list(parts, out, |part, out| match part {
            Geometry::LineString(line) if !mixed => {
                write_line(line, out);
                Ok(())
            }
            other => write_tagged(other, out),
        })?,
        Geometry::MultiSurface(parts) => write_list(parts, out, |part, out| match part {
            Geometry::Polygon(rings) if !mixed => write_list(rings, out, |ring, out| {
                write_line(ring, out);
                Ok(())
            }),
            other => write_tagged(other, out),
        })?,
    }
    Ok(())
}

fn write_list<T>(
    items: &[T],
    out: &mut String,
    mut item: impl FnMut(&T, &mut String) -> Result<(), WktWriteError>,
) -> Result<(), WktWriteError> {
    if items.is_empty() {
        out.push_str("EMPTY");
        return Ok(());
    }
    out.push('(');
    for (index, value) in items.iter().enumerate() {
        if index > 0 {
            out.push_str(", ");
        }
        item(value, out)?;
    }
    out.push(')');
    Ok(())
}

fn write_line(line: &[Position], out: &mut String) {
    if line.is_empty() {
        out.push_str("EMPTY");
        return;
    }
    out.push('(');
    for (index, position) in line.iter().enumerate() {
        if index > 0 {
            out.push_str(", ");
        }
        write_position(position, out);
    }
    out.push(')');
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
    use crate::{WktParser, WktWriteError};
    use uast_core::{Geometry, Position};

    #[test]
    fn geometries_are_written_as_iso_wkt() {
        assert_eq!(
            WktWriter::write(&Geometry::Point(Some(Position::xy(1.0, 2.5)))).unwrap(),
            "POINT (1 2.5)"
        );
        assert_eq!(
            WktWriter::write(&Geometry::LineString(vec![
                Position::xyz(0.0, 0.0, 1.0),
                Position::xyz(1.0, 1.0, 2.0)
            ]))
            .unwrap(),
            "LINESTRING Z (0 0 1, 1 1 2)"
        );
        assert_eq!(
            WktWriter::write(&Geometry::Point(None)).unwrap(),
            "POINT EMPTY"
        );
        assert_eq!(
            WktWriter::write(&Geometry::GeometryCollection(vec![
                Geometry::Point(None),
                Geometry::Point(Some(Position::xym(1.0, 2.0, 3.0)))
            ]))
            .unwrap(),
            "GEOMETRYCOLLECTION M (POINT EMPTY, POINT M (1 2 3))"
        );
    }

    #[test]
    fn mixed_collections_tag_each_member() {
        let mixed = Geometry::GeometryCollection(vec![
            Geometry::Point(Some(Position::xyz(1.0, 2.0, 3.0))),
            Geometry::Point(Some(Position::xy(4.0, 5.0))),
        ]);
        let text = WktWriter::write(&mixed).unwrap();
        assert_eq!(text, "GEOMETRYCOLLECTION (POINT Z (1 2 3), POINT (4 5))");
        assert_eq!(WktParser::parse(&text).unwrap().geometry, mixed);

        let curves = Geometry::MultiCurve(vec![
            Geometry::LineString(vec![
                Position::xym(0.0, 0.0, 1.0),
                Position::xym(1.0, 1.0, 2.0),
            ]),
            Geometry::LineString(vec![Position::xy(0.0, 0.0), Position::xy(1.0, 1.0)]),
        ]);
        let text = WktWriter::write(&curves).unwrap();
        assert_eq!(
            text,
            "MULTICURVE (LINESTRING M (0 0 1, 1 1 2), LINESTRING (0 0, 1 1))"
        );
        assert_eq!(WktParser::parse(&text).unwrap().geometry, curves);
    }

    #[test]
    fn unwritable_geometries_are_refused() {
        assert_eq!(
            WktWriter::write(&Geometry::Point(Some(Position::xy(f64::NAN, 2.0)))),
            Err(WktWriteError::NotFinite)
        );
        assert_eq!(
            WktWriter::write(&Geometry::Point(Some(Position::xy(f64::INFINITY, 2.0)))),
            Err(WktWriteError::NotFinite)
        );
        assert_eq!(
            WktWriter::write(&Geometry::LineString(vec![
                Position::xyz(0.0, 0.0, 1.0),
                Position::xy(1.0, 1.0)
            ])),
            Err(WktWriteError::MixedDimensions)
        );
    }
}
