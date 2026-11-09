//! The cursor well-known binary is read with.

use crate::{Wkb, WkbError};
use uast_core::{
    AttributeValue, ByteOrder, CoordinateDimension, CrsId, Envelope, GeoNode, Geometry,
    GeometryKind, NodeId, NodeType, Ordinate, Position, RingOrientation, Span, TreeBuilder,
};

/// How deeply geometries may nest; [`crate::WkbWriter`] refuses to write deeper.
pub(crate) const DEPTH_LIMIT: usize = 64;

/// EWKB's flags in the high bits of the type word.
const EWKB_Z: u32 = 0x8000_0000;
const EWKB_M: u32 = 0x4000_0000;
const EWKB_SRID: u32 = 0x2000_0000;

type Attributes = Vec<(String, AttributeValue)>;

/// A cursor over the bytes and the tree being built from them.
pub(crate) struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
    builder: TreeBuilder,
    /// Whether an EWKB flag was used anywhere.
    extended: bool,
    /// The SRID the outermost geometry states.
    srid: Option<i32>,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            at: 0,
            builder: TreeBuilder::new(),
            extended: false,
            srid: None,
        }
    }

    /// A WKB or EWKB geometry that is the whole of `bytes`.
    pub(crate) fn read_wkb(mut self) -> Result<Wkb, WkbError> {
        let (body, geometry) = self.geometry(0)?;
        self.finish_trailing()?;
        let language = if self.extended {
            "code:ewkb"
        } else {
            "code:wkb"
        };
        let crs = crs_of(self.srid);
        self.finish(body, language, geometry, None, crs)
    }

    /// A GeoPackage geometry blob: the `GP` header, an optional envelope, then WKB.
    pub(crate) fn read_geopackage(mut self) -> Result<Wkb, WkbError> {
        if self.bytes.get(..2) != Some(b"GP".as_slice()) {
            return Err(WkbError::BadHeader {
                offset: 0,
                expected: "the GeoPackage magic GP",
            });
        }
        let header = self.take(4)?;
        let (version, flags) = (header[2], header[3]);
        if flags & 0b0010_0000 != 0 {
            return Err(WkbError::BadHeader {
                offset: 3,
                expected: "a standard (not extended) GeoPackage geometry",
            });
        }
        let order = if flags & 1 == 1 {
            ByteOrder::Little
        } else {
            ByteOrder::Big
        };
        let envelope_code = (flags >> 1) & 0b111;
        let empty = flags & 0b1_0000 != 0;
        let srid = self.u32(order)? as i32;

        // The envelope is written axis by axis, minimum then maximum.
        let dimension = match envelope_code {
            0 => None,
            1 => Some(CoordinateDimension::Xy),
            2 => Some(CoordinateDimension::Xyz),
            3 => Some(CoordinateDimension::Xym),
            4 => Some(CoordinateDimension::Xyzm),
            _ => {
                return Err(WkbError::BadHeader {
                    offset: 3,
                    expected: "an envelope code from 0 to 4",
                });
            }
        };
        let envelope = match dimension {
            None => None,
            Some(dimension) => {
                let start = self.at;
                let mut children = Vec::new();
                let mut low = Vec::new();
                let mut high = Vec::new();
                for _ in 0..dimension.ordinates() {
                    let (node, min) = self.double(order)?;
                    children.push(node);
                    let (node, max) = self.double(order)?;
                    children.push(node);
                    low.push(min);
                    high.push(max);
                }
                let envelope = Envelope::new(
                    Position::of_ordinates(dimension, &low).expect("one per axis"),
                    Position::of_ordinates(dimension, &high).expect("one per axis"),
                )
                .expect("both corners share a dimension");
                Some((envelope, start, children))
            }
        };

        let (geometry_node, geometry) = self.geometry(0)?;
        self.finish_trailing()?;

        let mut children = Vec::new();
        if let Some((envelope, start, numbers)) = &envelope {
            let mut attributes = Vec::new();
            let positions = geometry.positions();
            if !positions.is_empty() {
                attributes.push((
                    "contains_ok".to_string(),
                    AttributeValue::Flag(positions.iter().all(|p| planar_contains(envelope, p))),
                ));
            }
            children.push(self.builder.push(
                GeoNode::Envelope.node_type(),
                span(*start, *start + numbers.len() * 8),
                attributes,
                numbers,
            )?);
        }
        children.push(geometry_node);

        // The srs_id names a row of the file's gpkg_spatial_ref_sys table, whose
        // authority and code this blob does not carry, so no CRS is claimed.
        let crs = None;
        let attributes: Attributes = vec![
            (
                "role".to_string(),
                AttributeValue::Text("geopackage-geometry".to_string()),
            ),
            (
                "version".to_string(),
                AttributeValue::Integer(version.into()),
            ),
            // A row of the file's gpkg_spatial_ref_sys table, not a CRS itself.
            ("srs_id".to_string(), AttributeValue::Integer(srid.into())),
            ("empty".to_string(), AttributeValue::Flag(empty)),
            // The header's claim, checked against the geometry it heads.
            (
                "empty_ok".to_string(),
                AttributeValue::Flag(empty == geometry.is_empty()),
            ),
            (
                "byte_order".to_string(),
                AttributeValue::Text(order.name().to_string()),
            ),
        ];
        let body = self
            .builder
            .push(NodeType::GROUP, span(0, self.at), attributes, &children)?;
        self.srid = Some(srid);
        self.finish(
            body,
            "code:geopackage",
            geometry,
            envelope.map(|(envelope, _, _)| envelope),
            crs,
        )
    }

    fn finish(
        mut self,
        body: NodeId,
        language: &str,
        geometry: Geometry,
        envelope: Option<Envelope>,
        crs: Option<CrsId>,
    ) -> Result<Wkb, WkbError> {
        let root = self.builder.push(
            NodeType::ROOT,
            span(0, self.bytes.len()),
            vec![(
                "language".to_string(),
                AttributeValue::Text(language.to_string()),
            )],
            &[body],
        )?;
        let tree = self.builder.finish(root)?;
        let issues = geometry.issues();
        Ok(Wkb {
            tree,
            geometry,
            srid: self.srid,
            crs,
            envelope,
            issues,
        })
    }

    fn finish_trailing(&self) -> Result<(), WkbError> {
        if self.at < self.bytes.len() {
            return Err(WkbError::TrailingBytes { offset: self.at });
        }
        Ok(())
    }

    // ----- bytes -----

    fn take(&mut self, length: usize) -> Result<&'a [u8], WkbError> {
        let bytes =
            self.bytes
                .get(self.at..self.at + length)
                .ok_or_else(|| WkbError::Truncated {
                    offset: self.at,
                    needed: (self.at + length).saturating_sub(self.bytes.len()),
                })?;
        self.at += length;
        Ok(bytes)
    }

    fn u32(&mut self, order: ByteOrder) -> Result<u32, WkbError> {
        let bytes = self.take(4)?;
        Ok(order.read_u32(bytes).expect("four bytes"))
    }

    /// A count of `each`-byte items, refused when the bytes left cannot hold that
    /// many, so a corrupt count cannot ask for a huge allocation.
    fn count(&mut self, order: ByteOrder, each: usize) -> Result<usize, WkbError> {
        let at = self.at;
        let count = self.u32(order)? as usize;
        let needed = count.saturating_mul(each);
        let left = self.bytes.len() - self.at;
        if needed > left {
            return Err(WkbError::Truncated {
                offset: at + 4,
                needed: needed - left,
            });
        }
        Ok(count)
    }

    /// One double, as a `Number` leaf over its eight bytes carrying its `value`.
    fn double(&mut self, order: ByteOrder) -> Result<(NodeId, Ordinate), WkbError> {
        let start = self.at;
        let bytes = self.take(8)?;
        let ordinate = Ordinate::from_bits(order.read_u64(bytes).expect("eight bytes"));
        let node = self.builder.push_leaf(
            NodeType::NUMBER,
            span(start, self.at),
            vec![(
                "value".to_string(),
                AttributeValue::Text(ordinate.to_string()),
            )],
        )?;
        Ok((node, ordinate))
    }

    fn position(
        &mut self,
        order: ByteOrder,
        dimension: CoordinateDimension,
    ) -> Result<(NodeId, Position), WkbError> {
        let start = self.at;
        let mut children = Vec::new();
        let mut ordinates = Vec::new();
        for _ in 0..dimension.ordinates() {
            let (node, ordinate) = self.double(order)?;
            children.push(node);
            ordinates.push(ordinate);
        }
        let position = Position::of_ordinates(dimension, &ordinates).expect("one per ordinate");
        let node = self.builder.push(
            GeoNode::Position.node_type(),
            span(start, self.at),
            Vec::new(),
            &children,
        )?;
        Ok((node, position))
    }

    /// A count, then that many positions, as the given node's children.
    fn positions(
        &mut self,
        order: ByteOrder,
        dimension: CoordinateDimension,
        children: &mut Vec<NodeId>,
    ) -> Result<Vec<Position>, WkbError> {
        let count = self.count(order, 8 * dimension.ordinates())?;
        let mut positions = Vec::with_capacity(count);
        for _ in 0..count {
            let (node, position) = self.position(order, dimension)?;
            children.push(node);
            positions.push(position);
        }
        Ok(positions)
    }

    // ----- geometry -----

    /// One geometry, from its byte-order byte to its last ordinate.
    fn geometry(&mut self, depth: usize) -> Result<(NodeId, Geometry), WkbError> {
        if depth > DEPTH_LIMIT {
            return Err(WkbError::DepthLimit { depth: DEPTH_LIMIT });
        }
        let start = self.at;
        let order = match self.take(1)?[0] {
            0 => ByteOrder::Big,
            1 => ByteOrder::Little,
            byte => {
                return Err(WkbError::BadByteOrder {
                    offset: start,
                    byte,
                });
            }
        };
        let code = self.u32(order)?;
        let bad_type = WkbError::BadType {
            offset: start + 1,
            code,
        };

        // ISO writes the dimension in the thousands of the code; EWKB in flag bits.
        let flags = code & 0xE000_0000;
        let base = code & 0x0FFF_FFFF;
        let iso = CoordinateDimension::of_iso_wkb_offset(base / 1000).ok_or(bad_type.clone())?;
        let kind = GeometryKind::of_wkb_code(base % 1000).ok_or(bad_type.clone())?;
        if flags != 0 {
            self.extended = true;
            if iso != CoordinateDimension::Xy {
                // Both spellings at once say nothing a reader can trust.
                return Err(bad_type);
            }
        }
        let dimension = CoordinateDimension::of(
            iso.has_z() || flags & EWKB_Z != 0,
            iso.has_m() || flags & EWKB_M != 0,
        );

        let mut attributes: Attributes = vec![
            (
                "byte_order".to_string(),
                AttributeValue::Text(order.name().to_string()),
            ),
            ("wkb_type".to_string(), AttributeValue::Integer(code.into())),
        ];
        if flags & EWKB_SRID != 0 {
            let srid = self.u32(order)? as i32;
            if depth == 0 {
                self.srid = Some(srid);
            }
            // One fact, one attribute: the CRS a positive SRID names, or the
            // SRID itself when it names none.
            match crs_of(Some(srid)) {
                Some(crs) => {
                    attributes.push(("crs".to_string(), AttributeValue::Text(crs.to_string())))
                }
                None => attributes.push(("srid".to_string(), AttributeValue::Integer(srid.into()))),
            }
        }

        let mut children = Vec::new();
        let geometry = match kind {
            GeometryKind::Point => {
                let (node, position) = self.position(order, dimension)?;
                children.push(node);
                // A point of NaNs is how WKB writes an empty point.
                Geometry::Point((!position.is_empty_marker()).then_some(position))
            }
            GeometryKind::LineString => {
                Geometry::LineString(self.positions(order, dimension, &mut children)?)
            }
            GeometryKind::CircularString => {
                Geometry::CircularString(self.positions(order, dimension, &mut children)?)
            }
            GeometryKind::Polygon | GeometryKind::Triangle => {
                let count = self.count(order, 4)?;
                let mut rings = Vec::with_capacity(count);
                for _ in 0..count {
                    let ring_start = self.at;
                    let mut ring_children = Vec::new();
                    let ring = self.positions(order, dimension, &mut ring_children)?;
                    let mut ring_attributes = Vec::new();
                    if !ring.is_empty() {
                        ring_attributes.push((
                            "closed".to_string(),
                            AttributeValue::Flag(ring[0].same_place(&ring[ring.len() - 1])),
                        ));
                        ring_attributes.push((
                            "orientation".to_string(),
                            AttributeValue::Text(RingOrientation::of(&ring).name().to_string()),
                        ));
                    }
                    children.push(self.builder.push(
                        GeoNode::Ring.node_type(),
                        span(ring_start, self.at),
                        ring_attributes,
                        &ring_children,
                    )?);
                    rings.push(ring);
                }
                if kind == GeometryKind::Polygon {
                    Geometry::Polygon(rings)
                } else {
                    Geometry::Triangle(rings)
                }
            }
            _ => {
                // Every other kind is a count of whole WKB geometries.
                let count = self.count(order, 5)?;
                let mut parts = Vec::with_capacity(count);
                for _ in 0..count {
                    let offset = self.at;
                    let (node, part) = self.geometry(depth + 1)?;
                    if !allows(kind, part.kind()) {
                        return Err(WkbError::BadMember {
                            offset,
                            expected: "a member this collection allows",
                        });
                    }
                    children.push(node);
                    parts.push(part);
                }
                collect(kind, parts).ok_or(WkbError::BadMember {
                    offset: start,
                    expected: "a non-empty point",
                })?
            }
        };

        let node = self.builder.push(
            GeoNode::Geometry(kind).node_type(),
            span(start, self.at),
            attributes,
            &children,
        )?;
        Ok((node, geometry))
    }
}

fn span(start: usize, end: usize) -> Span {
    Span::new(start as u64, end as u64).unwrap_or(Span::EMPTY)
}

/// The CRS a positive SRID names.
/// Whether a position is inside a GeoPackage envelope, read as minima and
/// maxima per axis. The blob names no CRS, so x does not wrap at the
/// antimeridian: a minimum above its maximum contains nothing. Only the axes
/// both have are compared.
fn planar_contains(envelope: &Envelope, position: &Position) -> bool {
    let within = |value: Option<Ordinate>, low: Option<Ordinate>, high: Option<Ordinate>| match (
        value, low, high,
    ) {
        (Some(value), Some(low), Some(high)) => {
            (low.value()..=high.value()).contains(&value.value())
        }
        _ => true,
    };
    within(Some(position.x), Some(envelope.min.x), Some(envelope.max.x))
        && within(Some(position.y), Some(envelope.min.y), Some(envelope.max.y))
        && within(position.z, envelope.min.z, envelope.max.z)
        && within(position.m, envelope.min.m, envelope.max.m)
}

fn crs_of(srid: Option<i32>) -> Option<CrsId> {
    srid.and_then(|srid| u32::try_from(srid).ok())
        .filter(|&srid| srid > 0)
        .map(CrsId::epsg)
}

/// Whether a collection of `kind` may hold a member of `member`.
fn allows(kind: GeometryKind, member: GeometryKind) -> bool {
    use GeometryKind::*;
    match kind {
        MultiPoint => member == Point,
        MultiLineString => member == LineString,
        MultiPolygon | PolyhedralSurface => member == Polygon,
        Tin => member == Triangle,
        CompoundCurve => matches!(member, LineString | CircularString),
        CurvePolygon | MultiCurve => matches!(member, LineString | CircularString | CompoundCurve),
        MultiSurface => matches!(member, Polygon | CurvePolygon),
        GeometryCollection => true,
        _ => false,
    }
}

/// The collection a list of members makes, or `None` when a multipoint holds an
/// empty point, which the model's multipoint cannot.
fn collect(kind: GeometryKind, parts: Vec<Geometry>) -> Option<Geometry> {
    let lines = |parts: Vec<Geometry>| {
        parts
            .into_iter()
            .map(|part| match part {
                Geometry::LineString(line) => line,
                _ => unreachable!("checked by allows"),
            })
            .collect()
    };
    let polygons = |parts: Vec<Geometry>| {
        parts
            .into_iter()
            .map(|part| match part {
                Geometry::Polygon(rings) | Geometry::Triangle(rings) => rings,
                _ => unreachable!("checked by allows"),
            })
            .collect()
    };
    Some(match kind {
        GeometryKind::MultiPoint => Geometry::MultiPoint(
            parts
                .into_iter()
                .map(|part| match part {
                    Geometry::Point(point) => point,
                    _ => unreachable!("checked by allows"),
                })
                .collect::<Option<Vec<_>>>()?,
        ),
        GeometryKind::MultiLineString => Geometry::MultiLineString(lines(parts)),
        GeometryKind::MultiPolygon => Geometry::MultiPolygon(polygons(parts)),
        GeometryKind::PolyhedralSurface => Geometry::PolyhedralSurface(polygons(parts)),
        GeometryKind::Tin => Geometry::Tin(polygons(parts)),
        GeometryKind::CompoundCurve => Geometry::CompoundCurve(parts),
        GeometryKind::CurvePolygon => Geometry::CurvePolygon(parts),
        GeometryKind::MultiCurve => Geometry::MultiCurve(parts),
        GeometryKind::MultiSurface => Geometry::MultiSurface(parts),
        _ => Geometry::GeometryCollection(parts),
    })
}
