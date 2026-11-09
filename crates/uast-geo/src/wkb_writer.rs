//! Writing a geometry as well-known binary.

use crate::WkbWriteError;
use crate::wkb_reader::DEPTH_LIMIT;
use serde::{Deserialize, Serialize};
use uast_core::{ByteOrder, CoordinateDimension, Geometry, Position};

/// Writes a [`Geometry`] as ISO well-known binary in a chosen byte order.
///
/// Every geometry, at every level of nesting, opens with its byte order and an
/// ISO type code (the WKB code plus 1000, 2000 or 3000 for `Z`, `M`, `ZM`). An
/// empty point is written as a point of NaNs, the convention every reader
/// understands, since WKB has no empty-point form of its own.
///
/// The members of a collection of geometries (`GEOMETRYCOLLECTION`,
/// `MULTICURVE`, …) each carry their own dimension in their own type code; a
/// collection whose members differ is coded without a dimension of its own.
/// One geometry whose positions differ has no encoding and is refused, as is a
/// point whose every ordinate is NaN (it would read back as the empty point) and
/// nesting deeper than [`crate::WkbParser`] reads.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WkbWriter;

impl WkbWriter {
    /// The geometry as WKB.
    pub fn write(geometry: &Geometry, order: ByteOrder) -> Result<Vec<u8>, WkbWriteError> {
        let mut out = Vec::new();
        write_geometry(geometry, CoordinateDimension::Xy, order, 0, &mut out)?;
        Ok(out)
    }
}

/// The one dimension every position has, `Ok(None)` when there are none, or
/// `Err` when they differ.
fn uniform(geometry: &Geometry) -> Result<Option<CoordinateDimension>, WkbWriteError> {
    let mut dimensions = geometry.positions().into_iter().map(Position::dimension);
    let Some(first) = dimensions.next() else {
        return Ok(None);
    };
    if dimensions.all(|dimension| dimension == first) {
        Ok(Some(first))
    } else {
        Err(WkbWriteError::MixedDimensions)
    }
}

/// Writes one geometry. `inherited` is the enclosing geometry's dimension, which
/// an empty geometry (a point of NaNs) takes as its own.
fn write_geometry(
    geometry: &Geometry,
    inherited: CoordinateDimension,
    order: ByteOrder,
    depth: usize,
    out: &mut Vec<u8>,
) -> Result<(), WkbWriteError> {
    if depth > DEPTH_LIMIT {
        return Err(WkbWriteError::DepthLimit { depth: DEPTH_LIMIT });
    }
    if let Geometry::Point(Some(point)) = geometry
        && point.is_empty_marker()
    {
        return Err(WkbWriteError::NanPoint);
    }
    let collection = matches!(
        geometry,
        Geometry::GeometryCollection(_)
            | Geometry::CompoundCurve(_)
            | Geometry::CurvePolygon(_)
            | Geometry::MultiCurve(_)
            | Geometry::MultiSurface(_)
    );
    let dimension = match uniform(geometry) {
        Ok(dimension) => dimension.unwrap_or(inherited),
        Err(_) if collection => CoordinateDimension::Xy,
        Err(error) => return Err(error),
    };
    out.push(match order {
        ByteOrder::Big => 0,
        ByteOrder::Little => 1,
    });
    let code = geometry.kind().wkb_code() + dimension.iso_wkb_offset();
    out.extend(order.write_u32(code));
    let count = |n: usize, out: &mut Vec<u8>| out.extend(order.write_u32(n as u32));
    match geometry {
        Geometry::Point(point) => match point {
            Some(point) => write_position(point, order, out),
            None => {
                for _ in 0..dimension.ordinates() {
                    out.extend(order.write_u64(f64::NAN.to_bits()));
                }
            }
        },
        Geometry::LineString(line) | Geometry::CircularString(line) => {
            count(line.len(), out);
            line.iter().for_each(|p| write_position(p, order, out));
        }
        Geometry::Polygon(rings) | Geometry::Triangle(rings) => {
            count(rings.len(), out);
            for ring in rings {
                count(ring.len(), out);
                ring.iter().for_each(|p| write_position(p, order, out));
            }
        }
        Geometry::MultiPoint(points) => {
            count(points.len(), out);
            for point in points {
                write_geometry(
                    &Geometry::Point(Some(*point)),
                    dimension,
                    order,
                    depth + 1,
                    out,
                )?;
            }
        }
        Geometry::MultiLineString(lines) => {
            count(lines.len(), out);
            for line in lines {
                write_geometry(
                    &Geometry::LineString(line.clone()),
                    dimension,
                    order,
                    depth + 1,
                    out,
                )?;
            }
        }
        Geometry::MultiPolygon(polygons) | Geometry::PolyhedralSurface(polygons) => {
            count(polygons.len(), out);
            for polygon in polygons {
                write_geometry(
                    &Geometry::Polygon(polygon.clone()),
                    dimension,
                    order,
                    depth + 1,
                    out,
                )?;
            }
        }
        Geometry::Tin(triangles) => {
            count(triangles.len(), out);
            for triangle in triangles {
                write_geometry(
                    &Geometry::Triangle(triangle.clone()),
                    dimension,
                    order,
                    depth + 1,
                    out,
                )?;
            }
        }
        Geometry::GeometryCollection(parts)
        | Geometry::CompoundCurve(parts)
        | Geometry::CurvePolygon(parts)
        | Geometry::MultiCurve(parts)
        | Geometry::MultiSurface(parts) => {
            count(parts.len(), out);
            for part in parts {
                write_geometry(part, dimension, order, depth + 1, out)?;
            }
        }
    }
    Ok(())
}

fn write_position(position: &Position, order: ByteOrder, out: &mut Vec<u8>) {
    for ordinate in position.ordinates() {
        out.extend(order.write_u64(ordinate.bits()));
    }
}
