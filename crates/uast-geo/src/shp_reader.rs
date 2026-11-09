//! The cursor `.shp` and `.shx` files are read with.

use crate::{LocatedIssue, ShapeType, ShapefileError, Shp, ShpRecord, Shx, ShxEntry};
use uast_core::{
    AttributeValue, CoordinateDimension, Envelope, GeoNode, Geometry, GeometryIssue, NodeId,
    NodeType, Ordinate, Position, RingOrientation, Span, TreeBuilder,
};

/// The header both files share is 100 bytes.
const HEADER_LENGTH: usize = 100;
/// The file code the header opens with, big-endian.
const FILE_CODE: i32 = 9994;
/// The one version the format has, little-endian.
const VERSION: i32 = 1000;

type Attributes = Vec<(String, AttributeValue)>;

/// What a header says, and the leaves read from it, waiting for their parents
/// until the records have been read and the box can be checked against them.
type HeaderParts = (
    Vec<NodeId>,
    Vec<NodeId>,
    ShapeType,
    Envelope,
    Option<(Ordinate, Ordinate)>,
    Attributes,
);

/// What a record's content reads as: its geometry node, its value, and the rules
/// it breaks that only the reader can see.
type Content = (NodeId, Geometry, Vec<GeometryIssue>);

/// A record box's four leaves, where it starts, and what it says.
/// Measures below this are the format's "no data".
const NO_DATA: f64 = -1e38;

type RecordBox = (Vec<NodeId>, usize, Envelope);

/// A cursor over the bytes, bounded by the record being read.
pub(crate) struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
    /// Where the structure being read must end: the record's stated end, or the file's.
    limit: usize,
    builder: TreeBuilder,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            at: 0,
            limit: bytes.len(),
            builder: TreeBuilder::new(),
        }
    }

    /// A main file: the header, then records to the end.
    pub(crate) fn read_shp(mut self) -> Result<Shp, ShapefileError> {
        let (leaves, box_leaves, shape_type, envelope, measure_range, header_attributes) =
            self.header()?;

        let mut records = Vec::new();
        let mut issues = Vec::new();
        let mut features = Vec::new();
        while self.at < self.bytes.len() {
            let record = self.record(shape_type, records.len(), &mut issues)?;
            features.push(record.node);
            records.push(record);
        }

        let positions: Vec<&Position> = records
            .iter()
            .filter_map(|record| record.geometry.as_ref())
            .flat_map(Geometry::positions)
            .collect();
        let contains_ok = positions.iter().all(|p| envelope.contains_planar(p));
        let header = self.header_nodes(leaves, box_leaves, header_attributes, Some(contains_ok))?;

        let mut children = vec![header];
        children.extend(features);
        let body = self.builder.push(
            NodeType::GROUP,
            span(0, self.bytes.len()),
            vec![
                (
                    "role".to_string(),
                    AttributeValue::Text("shapefile".to_string()),
                ),
                (
                    "shape_type".to_string(),
                    AttributeValue::Text(shape_type.name().to_string()),
                ),
            ],
            &children,
        )?;
        let tree = self.finish(body)?;
        Ok(Shp {
            tree,
            shape_type,
            envelope,
            measure_range,
            records,
            issues,
        })
    }

    /// An index: the header, then eight-byte entries to the end.
    pub(crate) fn read_shx(mut self) -> Result<Shx, ShapefileError> {
        let (leaves, box_leaves, shape_type, _, _, header_attributes) = self.header()?;
        let header = self.header_nodes(leaves, box_leaves, header_attributes, None)?;
        let mut children = vec![header];
        let mut entries = Vec::new();
        while self.at < self.bytes.len() {
            let start = self.at;
            let (offset_node, offset) = self.int_be()?;
            let (length_node, content_length) = self.int_be()?;
            if offset < 0 || content_length < 0 {
                return Err(ShapefileError::BadRecord {
                    offset: start,
                    expected: "a non-negative offset and length",
                });
            }
            children.push(self.builder.push(
                NodeType::GROUP,
                span(start, self.at),
                vec![(
                    "role".to_string(),
                    AttributeValue::Text("entry".to_string()),
                )],
                &[offset_node, length_node],
            )?);
            entries.push(ShxEntry {
                offset: offset as u32,
                content_length: content_length as u32,
            });
        }
        let body = self.builder.push(
            NodeType::GROUP,
            span(0, self.bytes.len()),
            vec![
                (
                    "role".to_string(),
                    AttributeValue::Text("shapefile-index".to_string()),
                ),
                (
                    "shape_type".to_string(),
                    AttributeValue::Text(shape_type.name().to_string()),
                ),
            ],
            &children,
        )?;
        let tree = self.finish(body)?;
        Ok(Shx {
            tree,
            shape_type,
            entries,
        })
    }

    fn finish(mut self, body: NodeId) -> Result<uast_core::Tree, ShapefileError> {
        let root = self.builder.push(
            NodeType::ROOT,
            span(0, self.bytes.len()),
            vec![(
                "language".to_string(),
                AttributeValue::Text("code:shapefile".to_string()),
            )],
            &[body],
        )?;
        Ok(self.builder.finish(root)?)
    }

    // ----- header -----

    fn header(&mut self) -> Result<HeaderParts, ShapefileError> {
        if self.bytes.len() < HEADER_LENGTH {
            return Err(ShapefileError::Truncated {
                offset: self.bytes.len(),
                needed: HEADER_LENGTH - self.bytes.len(),
            });
        }
        let (code_node, code) = self.int_be()?;
        if code != FILE_CODE {
            return Err(ShapefileError::BadHeader {
                offset: 0,
                expected: "the file code 9994",
            });
        }
        // Five unused integers, which the tree leaves uncovered.
        self.at = 24;
        let (length_node, length) = self.int_be()?;
        let (version_node, version) = self.int_le()?;
        let type_at = self.at;
        let (type_node, type_code) = self.int_le()?;
        let shape_type = ShapeType::of_code(type_code).ok_or(ShapefileError::BadShapeType {
            offset: type_at,
            code: type_code,
        })?;

        let mut box_leaves = Vec::new();
        let mut values = Vec::new();
        for _ in 0..8 {
            let (node, value) = self.double()?;
            box_leaves.push(node);
            values.push(value);
        }
        // Xmin, Ymin, Xmax, Ymax, Zmin, Zmax, Mmin, Mmax.
        let (min, max) = if shape_type.has_z() {
            (
                Position::of_ordinates(
                    CoordinateDimension::Xyz,
                    &[values[0], values[1], values[4]],
                ),
                Position::of_ordinates(
                    CoordinateDimension::Xyz,
                    &[values[2], values[3], values[5]],
                ),
            )
        } else {
            (
                Position::of_ordinates(CoordinateDimension::Xy, &values[0..2]),
                Position::of_ordinates(CoordinateDimension::Xy, &values[2..4]),
            )
        };
        let envelope = Envelope::new(
            min.expect("one ordinate per axis"),
            max.expect("one ordinate per axis"),
        )
        .expect("both corners share a dimension");
        let measure_range = shape_type.has_m().then_some((values[6], values[7]));

        let attributes = vec![
            (
                "role".to_string(),
                AttributeValue::Text("header".to_string()),
            ),
            (
                "length_ok".to_string(),
                AttributeValue::Flag(i64::from(length) * 2 == self.bytes.len() as i64),
            ),
            (
                "version_ok".to_string(),
                AttributeValue::Flag(version == VERSION),
            ),
        ];
        Ok((
            vec![code_node, length_node, version_node, type_node],
            box_leaves,
            shape_type,
            envelope,
            measure_range,
            attributes,
        ))
    }

    fn header_nodes(
        &mut self,
        mut leaves: Vec<NodeId>,
        box_leaves: Vec<NodeId>,
        attributes: Attributes,
        contains_ok: Option<bool>,
    ) -> Result<NodeId, ShapefileError> {
        let mut box_attributes = Vec::new();
        if let Some(ok) = contains_ok {
            box_attributes.push(("contains_ok".to_string(), AttributeValue::Flag(ok)));
        }
        let envelope = self.builder.push(
            GeoNode::Envelope.node_type(),
            span(36, HEADER_LENGTH),
            box_attributes,
            &box_leaves,
        )?;
        leaves.push(envelope);
        Ok(self
            .builder
            .push(NodeType::GROUP, span(0, HEADER_LENGTH), attributes, &leaves)?)
    }

    // ----- records -----

    fn record(
        &mut self,
        file_type: ShapeType,
        index: usize,
        issues: &mut Vec<LocatedIssue>,
    ) -> Result<ShpRecord, ShapefileError> {
        let offset = self.at;
        let (number_node, number) = self.int_be()?;
        let (length_node, words) = self.int_be()?;
        if words < 0 {
            return Err(ShapefileError::BadRecord {
                offset,
                expected: "a non-negative content length",
            });
        }
        let end = self.at + words as usize * 2;
        if end > self.bytes.len() {
            return Err(ShapefileError::Truncated {
                offset: self.at,
                needed: end - self.bytes.len(),
            });
        }
        self.limit = end;

        let type_at = self.at;
        let (type_node, code) = self.int_le()?;
        let shape_type = ShapeType::of_code(code).ok_or(ShapefileError::BadShapeType {
            offset: type_at,
            code,
        })?;
        let mut children = vec![number_node, length_node, type_node];
        let geometry = match shape_type {
            ShapeType::Null => None,
            _ => {
                let (node, geometry, found) = self.content(shape_type)?;
                children.push(node);
                for issue in geometry.issues().into_iter().chain(found) {
                    issues.push(LocatedIssue {
                        geometry: node,
                        issue,
                    });
                }
                Some(geometry)
            }
        };

        let length_ok = self.at == end;
        self.at = end;
        self.limit = self.bytes.len();
        let type_ok = shape_type == ShapeType::Null || shape_type == file_type;
        let node = self.builder.push(
            GeoNode::Feature.node_type(),
            span(offset, end),
            vec![
                ("number".to_string(), AttributeValue::Integer(number.into())),
                (
                    "number_ok".to_string(),
                    AttributeValue::Flag(i64::from(number) == index as i64 + 1),
                ),
                (
                    "shape_type".to_string(),
                    AttributeValue::Text(shape_type.name().to_string()),
                ),
                ("type_ok".to_string(), AttributeValue::Flag(type_ok)),
                ("length_ok".to_string(), AttributeValue::Flag(length_ok)),
            ],
            &children,
        )?;
        Ok(ShpRecord {
            node,
            number,
            offset,
            content_length: words as u32,
            geometry,
        })
    }

    /// The content after a record's shape type.
    fn content(&mut self, shape_type: ShapeType) -> Result<Content, ShapefileError> {
        let start = self.at;
        match shape_type {
            ShapeType::Point | ShapeType::PointZ | ShapeType::PointM => {
                let mut children = Vec::new();
                let mut ordinates = Vec::new();
                for _ in 0..2 {
                    let (node, value) = self.double()?;
                    children.push(node);
                    ordinates.push(value);
                }
                if shape_type.has_z() {
                    let (node, value) = self.double()?;
                    children.push(node);
                    ordinates.push(value);
                }
                // A PointZ's measure is optional in practice; a PointM's is not.
                let measured = shape_type.has_m()
                    && (shape_type == ShapeType::PointM || self.limit - self.at >= 8);
                if measured {
                    let (node, value) = self.double()?;
                    children.push(node);
                    ordinates.push(value);
                }
                let dimension = CoordinateDimension::of(shape_type.has_z(), measured);
                let position =
                    Position::of_ordinates(dimension, &ordinates).expect("one per ordinate");
                let position_node = self.builder.push(
                    GeoNode::Position.node_type(),
                    span(start, self.at),
                    Vec::new(),
                    &children,
                )?;
                let geometry = Geometry::Point(Some(position));
                let node = self.geometry_node(&geometry, start, &[position_node])?;
                Ok((node, geometry, Vec::new()))
            }
            ShapeType::MultiPoint | ShapeType::MultiPointZ | ShapeType::MultiPointM => {
                let record_box = self.record_box()?;
                let (count_node, count) = self.count(16)?;
                let (points_node, xy) = self.points(count)?;
                let mut children = vec![count_node, points_node];
                let positions = self.heights_and_measures(shape_type, xy, &mut children)?;
                let geometry = Geometry::MultiPoint(positions);
                children.insert(0, self.box_node(record_box, &geometry)?);
                let node = self.geometry_node(&geometry, start, &children)?;
                Ok((node, geometry, Vec::new()))
            }
            ShapeType::PolyLine
            | ShapeType::PolyLineZ
            | ShapeType::PolyLineM
            | ShapeType::Polygon
            | ShapeType::PolygonZ
            | ShapeType::PolygonM
            | ShapeType::MultiPatch => {
                let record_box = self.record_box()?;
                let (parts_count_node, parts_count) = self.count(4)?;
                let (points_count_node, points_count) = self.count(16)?;
                let (parts_node, parts) = self.ints("parts", parts_count)?;
                let mut children = vec![parts_count_node, points_count_node, parts_node];
                let part_types = if shape_type == ShapeType::MultiPatch {
                    let (node, types) = self.ints("part_types", parts_count)?;
                    children.push(node);
                    Some(types)
                } else {
                    None
                };
                let (points_node, xy) = self.points(points_count)?;
                children.push(points_node);
                let positions = self.heights_and_measures(shape_type, xy, &mut children)?;
                let parts = split(&positions, &parts).ok_or(ShapefileError::BadRecord {
                    offset: start,
                    expected: "part indexes from 0, rising, within the points",
                })?;

                let (geometry, found) = match (shape_type, part_types) {
                    (ShapeType::MultiPatch, Some(types)) => (
                        patches(&parts, &types).ok_or(ShapefileError::BadRecord {
                            offset: start,
                            expected: "part types from 0 to 5",
                        })?,
                        Vec::new(),
                    ),
                    (ShapeType::PolyLine | ShapeType::PolyLineZ | ShapeType::PolyLineM, _) => {
                        let mut lines: Vec<Vec<Position>> =
                            parts.into_iter().map(<[Position]>::to_vec).collect();
                        let geometry = if lines.len() == 1 {
                            Geometry::LineString(lines.remove(0))
                        } else {
                            Geometry::MultiLineString(lines)
                        };
                        (geometry, Vec::new())
                    }
                    _ => polygons(&parts),
                };
                children.insert(0, self.box_node(record_box, &geometry)?);
                let node = self.geometry_node(&geometry, start, &children)?;
                Ok((node, geometry, found))
            }
            ShapeType::Null => unreachable!("a null shape has no content"),
        }
    }

    fn geometry_node(
        &mut self,
        geometry: &Geometry,
        start: usize,
        children: &[NodeId],
    ) -> Result<NodeId, ShapefileError> {
        Ok(self.builder.push(
            GeoNode::Geometry(geometry.kind()).node_type(),
            span(start, self.at),
            Vec::new(),
            children,
        )?)
    }

    /// A record's box: Xmin, Ymin, Xmax, Ymax. Its leaves are read now and its
    /// node pushed once the geometry it should bound is known.
    fn record_box(&mut self) -> Result<RecordBox, ShapefileError> {
        let start = self.at;
        let mut leaves = Vec::new();
        let mut values = Vec::new();
        for _ in 0..4 {
            let (node, value) = self.double()?;
            leaves.push(node);
            values.push(value);
        }
        let corner = |x: Ordinate, y: Ordinate| {
            Position::of_ordinates(CoordinateDimension::Xy, &[x, y]).expect("two ordinates")
        };
        let envelope = Envelope::new(corner(values[0], values[1]), corner(values[2], values[3]))
            .expect("both corners are two-dimensional");
        Ok((leaves, start, envelope))
    }

    /// A record's box node, with the verdict on whether it bounds the geometry.
    fn box_node(
        &mut self,
        (leaves, start, envelope): RecordBox,
        geometry: &Geometry,
    ) -> Result<NodeId, ShapefileError> {
        let positions = geometry.positions();
        let mut attributes = Vec::new();
        if !positions.is_empty() {
            attributes.push((
                "contains_ok".to_string(),
                AttributeValue::Flag(positions.iter().all(|p| envelope.contains_planar(p))),
            ));
        }
        Ok(self.builder.push(
            GeoNode::Envelope.node_type(),
            span(start, start + 32),
            attributes,
            &leaves,
        )?)
    }

    /// The x and y of `count` points, as a group of `Position` nodes.
    fn points(
        &mut self,
        count: usize,
    ) -> Result<(NodeId, Vec<(Ordinate, Ordinate)>), ShapefileError> {
        let start = self.at;
        let mut nodes = Vec::with_capacity(count);
        let mut values = Vec::with_capacity(count);
        for _ in 0..count {
            let at = self.at;
            let (x_node, x) = self.double()?;
            let (y_node, y) = self.double()?;
            nodes.push(self.builder.push(
                GeoNode::Position.node_type(),
                span(at, self.at),
                Vec::new(),
                &[x_node, y_node],
            )?);
            values.push((x, y));
        }
        let node = self.group("points", start, &nodes)?;
        Ok((node, values))
    }

    /// The height and measure arrays that follow the points, as far as the type
    /// and the record's length say they are there, joined to the points.
    fn heights_and_measures(
        &mut self,
        shape_type: ShapeType,
        xy: Vec<(Ordinate, Ordinate)>,
        children: &mut Vec<NodeId>,
    ) -> Result<Vec<Position>, ShapefileError> {
        let count = xy.len();
        let heights = if shape_type.has_z() {
            let (node, values) = self.range_and_values("z", count)?;
            children.push(node);
            Some(values)
        } else {
            None
        };
        // A Z type's measures are there when the record is long enough for them.
        let measured =
            shape_type.has_m() && (!shape_type.has_z() || self.limit - self.at >= 16 + 8 * count);
        let measures = if measured {
            let (node, values) = self.range_and_values("m", count)?;
            children.push(node);
            Some(values)
        } else {
            None
        };
        let dimension = CoordinateDimension::of(heights.is_some(), measures.is_some());
        Ok(xy
            .into_iter()
            .enumerate()
            .map(|(index, (x, y))| {
                let mut ordinates = vec![x, y];
                ordinates.extend(heights.as_ref().map(|z| z[index]));
                ordinates.extend(measures.as_ref().map(|m| m[index]));
                Position::of_ordinates(dimension, &ordinates).expect("one per ordinate")
            })
            .collect())
    }

    /// A range (minimum, maximum) and then one double per point, as a group.
    fn range_and_values(
        &mut self,
        role: &str,
        count: usize,
    ) -> Result<(NodeId, Vec<Ordinate>), ShapefileError> {
        self.room(16 + 8 * count)?;
        let start = self.at;
        let mut nodes = Vec::with_capacity(count + 2);
        let mut range = [0.0; 2];
        for bound in &mut range {
            let (node, value) = self.double()?;
            nodes.push(node);
            *bound = value.value();
        }
        let mut values = Vec::with_capacity(count);
        for _ in 0..count {
            let (node, value) = self.double()?;
            nodes.push(node);
            values.push(value);
        }
        // The range's claim, checked against the values it bounds. A measure
        // below -10^38 is the format's "no data", which no range bounds.
        let stated: Vec<f64> = values
            .iter()
            .map(|value| value.value())
            .filter(|&value| !(role == "m" && value < NO_DATA))
            .collect();
        let mut attributes = vec![("role".to_string(), AttributeValue::Text(role.to_string()))];
        if !stated.is_empty() {
            let [low, high] = range;
            attributes.push((
                "contains_ok".to_string(),
                AttributeValue::Flag(stated.iter().all(|value| (low..=high).contains(value))),
            ));
        }
        let node = self
            .builder
            .push(NodeType::GROUP, span(start, self.at), attributes, &nodes)?;
        Ok((node, values))
    }

    /// `count` little-endian integers, as a group.
    fn ints(&mut self, role: &str, count: usize) -> Result<(NodeId, Vec<i32>), ShapefileError> {
        self.room(4 * count)?;
        let start = self.at;
        let mut nodes = Vec::with_capacity(count);
        let mut values = Vec::with_capacity(count);
        for _ in 0..count {
            let (node, value) = self.int_le()?;
            nodes.push(node);
            values.push(value);
        }
        Ok((self.group(role, start, &nodes)?, values))
    }

    fn group(
        &mut self,
        role: &str,
        start: usize,
        children: &[NodeId],
    ) -> Result<NodeId, ShapefileError> {
        Ok(self.builder.push(
            NodeType::GROUP,
            span(start, self.at),
            vec![("role".to_string(), AttributeValue::Text(role.to_string()))],
            children,
        )?)
    }

    // ----- bytes -----

    /// A little-endian count of `each`-byte items, refused when the record cannot
    /// hold that many, so a corrupt count cannot ask for a huge allocation.
    fn count(&mut self, each: usize) -> Result<(NodeId, usize), ShapefileError> {
        let at = self.at;
        let (node, count) = self.int_le()?;
        if count < 0 {
            return Err(ShapefileError::BadRecord {
                offset: at,
                expected: "a non-negative count",
            });
        }
        self.room((count as usize).saturating_mul(each))?;
        Ok((node, count as usize))
    }

    fn room(&self, needed: usize) -> Result<(), ShapefileError> {
        let left = self.limit - self.at;
        if needed > left {
            return Err(ShapefileError::Truncated {
                offset: self.at,
                needed: needed - left,
            });
        }
        Ok(())
    }

    fn take(&mut self, length: usize) -> Result<&'a [u8], ShapefileError> {
        self.room(length)?;
        let bytes = &self.bytes[self.at..self.at + length];
        self.at += length;
        Ok(bytes)
    }

    fn int_be(&mut self) -> Result<(NodeId, i32), ShapefileError> {
        let start = self.at;
        let bytes = self.take(4)?;
        let value = i32::from_be_bytes(bytes.try_into().expect("four bytes"));
        Ok((self.integer_leaf(start, value)?, value))
    }

    fn int_le(&mut self) -> Result<(NodeId, i32), ShapefileError> {
        let start = self.at;
        let bytes = self.take(4)?;
        let value = i32::from_le_bytes(bytes.try_into().expect("four bytes"));
        Ok((self.integer_leaf(start, value)?, value))
    }

    fn integer_leaf(&mut self, start: usize, value: i32) -> Result<NodeId, ShapefileError> {
        Ok(self.builder.push_leaf(
            NodeType::NUMBER,
            span(start, self.at),
            vec![("value".to_string(), AttributeValue::Integer(value.into()))],
        )?)
    }

    /// One little-endian double, as a `Number` leaf carrying its `value`.
    fn double(&mut self) -> Result<(NodeId, Ordinate), ShapefileError> {
        let start = self.at;
        let bytes = self.take(8)?;
        let ordinate =
            Ordinate::from_bits(u64::from_le_bytes(bytes.try_into().expect("eight bytes")));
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
}

fn span(start: usize, end: usize) -> Span {
    Span::new(start as u64, end as u64).unwrap_or(Span::EMPTY)
}

/// The positions cut at the part indexes, when the indexes start at 0 and rise
/// within the positions.
fn split<'p>(positions: &'p [Position], parts: &[i32]) -> Option<Vec<&'p [Position]>> {
    if parts.is_empty() {
        return positions.is_empty().then(Vec::new);
    }
    if parts[0] != 0 {
        return None;
    }
    let mut starts = Vec::with_capacity(parts.len());
    for &part in parts {
        let part = usize::try_from(part).ok()?;
        if part >= positions.len() || starts.last().is_some_and(|&last| part <= last) {
            return None;
        }
        starts.push(part);
    }
    let ends = starts.iter().skip(1).copied().chain([positions.len()]);
    Some(
        starts
            .iter()
            .zip(ends)
            .map(|(&start, end)| &positions[start..end])
            .collect(),
    )
}

/// A shapefile polygon's rings sorted into polygons. The format has no part
/// that says which hole belongs to which exterior; its rule is the winding —
/// exteriors clockwise, holes counter-clockwise — and a hole lies inside its
/// exterior. A counter-clockwise ring inside no exterior is kept as an exterior
/// of its own and reported as wound the wrong way.
fn polygons(rings: &[&[Position]]) -> (Geometry, Vec<GeometryIssue>) {
    let mut polygons: Vec<Vec<Vec<Position>>> = Vec::new();
    let mut wrong: Vec<usize> = Vec::new();
    let mut holes = Vec::new();
    for ring in rings {
        match RingOrientation::of(ring) {
            RingOrientation::CounterClockwise => holes.push(*ring),
            _ => polygons.push(vec![ring.to_vec()]),
        }
    }
    for hole in holes {
        let inside = hole.first().and_then(|first| {
            polygons
                .iter()
                .enumerate()
                .filter(|(_, polygon)| encloses(&polygon[0], first))
                .min_by(|(_, a), (_, b)| area(&a[0]).total_cmp(&area(&b[0])))
                .map(|(index, _)| index)
        });
        match inside {
            Some(index) => polygons[index].push(hole.to_vec()),
            None => {
                wrong.push(polygons.len());
                polygons.push(vec![hole.to_vec()]);
            }
        }
    }
    let single = polygons.len() == 1;
    let issues = wrong
        .into_iter()
        .map(|index| GeometryIssue::WrongOrientation {
            path: if single { vec![0] } else { vec![index, 0] },
            expected: RingOrientation::Clockwise,
            found: RingOrientation::CounterClockwise,
        })
        .collect();
    let geometry = match polygons.len() {
        0 => Geometry::Polygon(Vec::new()),
        1 => Geometry::Polygon(polygons.remove(0)),
        _ => Geometry::MultiPolygon(polygons),
    };
    (geometry, issues)
}

/// A multipatch's parts as the polygons of one surface: each strip and fan
/// unrolled into triangles, each outer or first ring starting a polygon, and
/// each inner ring or following ring added to the polygon before it.
fn patches(parts: &[&[Position]], types: &[i32]) -> Option<Geometry> {
    let mut polygons: Vec<Vec<Vec<Position>>> = Vec::new();
    let triangle = |a: Position, b: Position, c: Position| vec![vec![a, b, c, a]];
    for (part, &kind) in parts.iter().zip(types) {
        match kind {
            // A triangle strip: each run of three, every second one turned over
            // so that all the faces wind the same way.
            0 => polygons.extend(part.windows(3).enumerate().map(|(i, w)| {
                if i % 2 == 0 {
                    triangle(w[0], w[1], w[2])
                } else {
                    triangle(w[1], w[0], w[2])
                }
            })),
            // A triangle fan: the first position and each following pair.
            1 => {
                if let Some((&hub, rest)) = part.split_first() {
                    polygons.extend(rest.windows(2).map(|w| triangle(hub, w[0], w[1])));
                }
            }
            // An outer ring or a first ring starts a polygon.
            2 | 4 => polygons.push(vec![part.to_vec()]),
            // An inner ring or a following ring joins the polygon before it.
            3 | 5 => match polygons.last_mut() {
                Some(polygon) => polygon.push(part.to_vec()),
                None => polygons.push(vec![part.to_vec()]),
            },
            _ => return None,
        }
    }
    Some(Geometry::PolyhedralSurface(polygons))
}

/// Whether a point lies inside a ring, by counting the edges a ray to the right
/// crosses.
fn encloses(ring: &[Position], point: &Position) -> bool {
    let (px, py) = (point.x.value(), point.y.value());
    let mut inside = false;
    for (a, b) in ring.iter().zip(ring.iter().skip(1)) {
        let (ax, ay, bx, by) = (a.x.value(), a.y.value(), b.x.value(), b.y.value());
        if (ay > py) != (by > py) && px < ax + (py - ay) / (by - ay) * (bx - ax) {
            inside = !inside;
        }
    }
    inside
}

/// A ring's unsigned area, to choose the innermost of several enclosing rings.
fn area(ring: &[Position]) -> f64 {
    let Some(first) = ring.first() else {
        return 0.0;
    };
    let (x0, y0) = (first.x.value(), first.y.value());
    ring.iter()
        .zip(ring.iter().skip(1))
        .map(|(a, b)| {
            let (ax, ay) = (a.x.value() - x0, a.y.value() - y0);
            let (bx, by) = (b.x.value() - x0, b.y.value() - y0);
            ax * by - bx * ay
        })
        .sum::<f64>()
        .abs()
        / 2.0
}
