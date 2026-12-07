//! The cursor a GeoJSON document is re-typed with.

use crate::{GeoJson, GeoJsonError, GeoJsonVersion, LocatedIssue};
use uast_core::{
    AttributeKey, AttributeValue, CrsId, Envelope, GeoNode, Geometry, GeometryIssue, GeometryKind,
    NodeId, NodeType, Ordinate, Position, RingOrientation, Span, Tree, TreeBuilder,
};

/// One member of a JSON object: its key as written without the quotes, the
/// member node, and the value node.
struct Member {
    key: String,
    member: NodeId,
    value: NodeId,
}

/// Re-types a JSON tree into a GeoJSON one, building the geometries on the way.
pub(crate) struct Reader<'a> {
    source: &'a str,
    json: &'a Tree,
    version: GeoJsonVersion,
    builder: TreeBuilder,
    geometries: Vec<(NodeId, Geometry)>,
    issues: Vec<LocatedIssue>,
}

type Attributes = Vec<(String, AttributeValue)>;

impl<'a> Reader<'a> {
    pub(crate) fn new(source: &'a str, json: &'a Tree) -> Self {
        Self {
            source,
            json,
            version: GeoJsonVersion::Rfc7946,
            builder: TreeBuilder::new(),
            geometries: Vec::new(),
            issues: Vec::new(),
        }
    }

    pub(crate) fn read(mut self) -> Result<GeoJson, GeoJsonError> {
        let body = self.json.body().expect("a JSON tree has a body");
        let offset = self.json.node(body).span.start;

        // A `crs` member is what the 2008 specification has and RFC 7946 removed.
        let crs_member = self
            .object_members(body)
            .and_then(|members| members.into_iter().find(|m| m.key == "crs"));
        let (version, crs) = match &crs_member {
            None => (GeoJsonVersion::Rfc7946, Some(CrsId::crs84())),
            Some(member) => (GeoJsonVersion::Draft2008, self.named_crs(member.value)),
        };
        self.version = version;
        let mut top = Vec::new();
        if let Some(crs) = &crs {
            top.push(("crs".to_string(), AttributeValue::Text(crs.to_string())));
        }

        let (node, _, _) = self
            .geo_object(body, top)?
            .ok_or(GeoJsonError::NotGeoJson { offset })?;

        let root = self.builder.push(
            NodeType::ROOT,
            Span::new(0, self.source.len() as u64).unwrap_or(Span::EMPTY),
            vec![(
                AttributeKey::Language.into(),
                AttributeValue::Text(version.language().to_string()),
            )],
            &[node],
        )?;
        let tree = self.builder.finish(root)?;
        Ok(GeoJson {
            tree,
            version,
            crs,
            geometries: self.geometries,
            issues: self.issues,
        })
    }

    // ----- reading the JSON tree -----

    fn span(&self, id: NodeId) -> Span {
        self.json.node(id).span
    }

    fn offset(&self, id: NodeId) -> u64 {
        self.span(id).start
    }

    fn text(&self, id: NodeId) -> &'a str {
        let span = self.span(id);
        &self.source[span.start as usize..span.end as usize]
    }

    /// The structural children of a node: everything but tokens.
    fn children(&self, id: NodeId) -> Vec<NodeId> {
        self.json
            .node(id)
            .children
            .iter()
            .copied()
            .filter(|&child| self.json.node(child).node_type != NodeType::TOKEN)
            .collect()
    }

    /// The string a `String` node holds, decoded: `"\u0074ype"` is `type`. The
    /// tree keeps the literal as written; only comparisons use the decoded value.
    fn string(&self, id: NodeId) -> Option<String> {
        if self.json.node(id).node_type != NodeType::STRING {
            return None;
        }
        // The JSON reader has checked the literal against the grammar.
        serde_json::from_str(self.text(id)).ok()
    }

    fn object_members(&self, id: NodeId) -> Option<Vec<Member>> {
        if self.json.node(id).node_type != NodeType::OBJECT {
            return None;
        }
        Some(
            self.children(id)
                .into_iter()
                .map(|member| {
                    let parts = self.children(member);
                    Member {
                        key: self.string(parts[0]).unwrap_or_default(),
                        member,
                        value: parts[1],
                    }
                })
                .collect(),
        )
    }

    fn array_elements(
        &self,
        id: NodeId,
        expected: &'static str,
    ) -> Result<Vec<NodeId>, GeoJsonError> {
        if self.json.node(id).node_type != NodeType::ARRAY {
            return Err(GeoJsonError::BadShape {
                offset: self.offset(id),
                expected,
            });
        }
        Ok(self.children(id))
    }

    /// The CRS a 2008 `crs` member names: `{"type": "name", "properties":
    /// {"name": "urn:ogc:def:crs:EPSG::3857"}}`. A `link` CRS is not followed.
    fn named_crs(&self, value: NodeId) -> Option<CrsId> {
        let members = self.object_members(value)?;
        let kind = members.iter().find(|m| m.key == "type")?;
        if self.string(kind.value)? != "name" {
            return None;
        }
        let properties = members.iter().find(|m| m.key == "properties")?;
        let name = self
            .object_members(properties.value)?
            .into_iter()
            .find(|m| m.key == "name")?;
        self.string(name.value)?.parse().ok()
    }

    // ----- building the new tree -----

    /// Copies a JSON subtree unchanged.
    fn copy(&mut self, id: NodeId) -> Result<NodeId, GeoJsonError> {
        let children: Vec<NodeId> = self.json.node(id).children.clone();
        let mut copied = Vec::with_capacity(children.len());
        for child in children {
            copied.push(self.copy(child)?);
        }
        let node = self.json.node(id);
        Ok(self
            .builder
            .push(node.node_type, node.span, node.attributes.clone(), &copied)?)
    }

    /// Re-types a node: the same span and attributes, a new type and new children.
    fn retyped(
        &mut self,
        id: NodeId,
        node_type: NodeType,
        mut attributes: Attributes,
        children: &[NodeId],
    ) -> Result<NodeId, GeoJsonError> {
        attributes.extend(self.json.node(id).attributes.iter().cloned());
        Ok(self
            .builder
            .push(node_type, self.span(id), attributes, children)?)
    }

    /// A member with its key copied and its value already built.
    fn member(&mut self, member: &Member, value: NodeId) -> Result<NodeId, GeoJsonError> {
        let key = self.children(member.member)[0];
        let key = self.copy(key)?;
        self.retyped(member.member, NodeType::MEMBER, Vec::new(), &[key, value])
    }

    /// A GeoJSON object: a feature collection, a feature or a geometry. Returns
    /// the node and every position it holds (for its `bbox`), or `None` when the
    /// value is not a GeoJSON object at all.
    fn geo_object(
        &mut self,
        id: NodeId,
        attributes: Attributes,
    ) -> Result<Option<(NodeId, GeoNode, Vec<Position>)>, GeoJsonError> {
        let Some(members) = self.object_members(id) else {
            return Ok(None);
        };
        let Some(kind) = members
            .iter()
            .find(|m| m.key == "type")
            .and_then(|m| self.string(m.value))
        else {
            return Ok(None);
        };

        let node = match kind.as_str() {
            "FeatureCollection" => GeoNode::FeatureCollection,
            "Feature" => GeoNode::Feature,
            other => match GeometryKind::from_name(other).filter(|kind| kind.is_geojson()) {
                Some(kind) => GeoNode::Geometry(kind),
                None => return Ok(None),
            },
        };

        let mut built: Vec<Option<NodeId>> = vec![None; members.len()];
        let mut positions = Vec::new();
        let mut geometry_parts = Vec::new();
        let mut coordinates: Option<(Geometry, Vec<GeometryIssue>)> = None;

        for (index, member) in members.iter().enumerate() {
            let value = match (node, member.key.as_str()) {
                (GeoNode::FeatureCollection, "features") => {
                    let mut features = Vec::new();
                    for element in self.array_elements(member.value, "an array of features")? {
                        let (feature, _, held) = self
                            .geo_object(element, Vec::new())?
                            .filter(|(_, kind, _)| *kind == GeoNode::Feature)
                            .ok_or(GeoJsonError::BadShape {
                                offset: self.offset(element),
                                expected: "a Feature",
                            })?;
                        positions.extend(held);
                        features.push(feature);
                    }
                    self.retyped(member.value, NodeType::ARRAY, Vec::new(), &features)?
                }
                (GeoNode::Feature, "geometry")
                    if self.json.node(member.value).node_type != NodeType::NULL =>
                {
                    let (geometry, _, held) = self
                        .geo_object(member.value, Vec::new())?
                        .filter(|(_, kind, _)| kind.geometry_kind().is_some())
                        .ok_or(GeoJsonError::BadShape {
                            offset: self.offset(member.value),
                            expected: "a geometry or null",
                        })?;
                    positions.extend(held);
                    geometry
                }
                (GeoNode::Feature, "properties")
                    if !matches!(
                        self.json.node(member.value).node_type,
                        NodeType::OBJECT | NodeType::NULL
                    ) =>
                {
                    return Err(GeoJsonError::BadShape {
                        offset: self.offset(member.value),
                        expected: "an object or null",
                    });
                }
                (GeoNode::Feature, "properties")
                    if self.json.node(member.value).node_type == NodeType::OBJECT =>
                {
                    let mut copied = Vec::new();
                    for child in self.json.node(member.value).children.clone() {
                        copied.push(self.copy(child)?);
                    }
                    self.retyped(
                        member.value,
                        GeoNode::Properties.node_type(),
                        Vec::new(),
                        &copied,
                    )?
                }
                (GeoNode::Geometry(GeometryKind::GeometryCollection), "geometries") => {
                    let mut members_built = Vec::new();
                    for element in self.array_elements(member.value, "an array of geometries")? {
                        let (geometry, _, held) = self
                            .geo_object(element, Vec::new())?
                            .filter(|(_, kind, _)| kind.geometry_kind().is_some())
                            .ok_or(GeoJsonError::BadShape {
                                offset: self.offset(element),
                                expected: "a geometry",
                            })?;
                        // A geometry's value is the last one `geo_object` recorded.
                        let (_, part) = self.geometries.last().expect("a geometry was recorded");
                        geometry_parts.push(part.clone());
                        positions.extend(held);
                        members_built.push(geometry);
                    }
                    self.retyped(member.value, NodeType::ARRAY, Vec::new(), &members_built)?
                }
                (GeoNode::Geometry(kind), "coordinates")
                    if kind != GeometryKind::GeometryCollection =>
                {
                    let (value, geometry, pending) = self.coordinates(member.value, kind)?;
                    positions.extend(geometry.positions().into_iter().copied());
                    coordinates = Some((geometry, pending));
                    value
                }
                (_, "crs") => {
                    let mut copied = Vec::new();
                    for child in self.json.node(member.value).children.clone() {
                        copied.push(self.copy(child)?);
                    }
                    self.retyped(member.value, GeoNode::Crs.node_type(), Vec::new(), &copied)?
                }
                // The box is built last, once the positions it bounds are known.
                (_, "bbox") => continue,
                _ => self.copy(member.value)?,
            };
            built[index] = Some(self.member(member, value)?);
        }

        for (index, member) in members.iter().enumerate() {
            if member.key == "bbox" {
                let envelope = self.envelope(member.value, &positions)?;
                built[index] = Some(self.member(member, envelope)?);
            }
        }

        // RFC 7946 §3.2–3.3: a feature has `geometry` and `properties` (either may
        // be null), a collection has `features`.
        let required: &[&'static str] = match node {
            GeoNode::FeatureCollection => &["features"],
            GeoNode::Feature => &["geometry", "properties"],
            _ => &[],
        };
        for &name in required {
            if !members.iter().any(|m| m.key == name) {
                return Err(GeoJsonError::MissingMember {
                    offset: self.offset(id),
                    member: name,
                });
            }
        }

        let geometry = match node {
            GeoNode::Geometry(GeometryKind::GeometryCollection) => {
                if !members.iter().any(|m| m.key == "geometries") {
                    return Err(GeoJsonError::MissingMember {
                        offset: self.offset(id),
                        member: "geometries",
                    });
                }
                Some((Geometry::GeometryCollection(geometry_parts), Vec::new()))
            }
            GeoNode::Geometry(_) => Some(coordinates.ok_or(GeoJsonError::MissingMember {
                offset: self.offset(id),
                member: "coordinates",
            })?),
            _ => None,
        };

        let children: Vec<NodeId> = built.into_iter().flatten().collect();
        let built = self.retyped(id, node.node_type(), attributes, &children)?;

        if let Some((geometry, pending)) = geometry {
            // A collection's members have reported their own issues.
            if geometry.kind() != GeometryKind::GeometryCollection {
                for issue in geometry.issues().into_iter().chain(pending) {
                    self.issues.push(LocatedIssue {
                        geometry: built,
                        issue,
                    });
                }
            }
            self.geometries.push((built, geometry));
        }
        Ok(Some((built, node, positions)))
    }

    // ----- coordinates -----

    /// A geometry's `coordinates`, by kind: the value node, the geometry, and the
    /// winding issues RFC 7946's right-hand rule finds.
    fn coordinates(
        &mut self,
        id: NodeId,
        kind: GeometryKind,
    ) -> Result<(NodeId, Geometry, Vec<GeometryIssue>), GeoJsonError> {
        let mut pending = Vec::new();
        let (node, geometry) = match kind {
            GeometryKind::Point => {
                // An empty array is GeoJSON's empty point.
                if self.json.node(id).node_type == NodeType::ARRAY && self.children(id).is_empty() {
                    (self.copy(id)?, Geometry::Point(None))
                } else {
                    let (node, position) = self.position(id)?;
                    (node, Geometry::Point(Some(position)))
                }
            }
            GeometryKind::LineString | GeometryKind::MultiPoint => {
                let (node, line) = self.positions(id)?;
                let geometry = if kind == GeometryKind::LineString {
                    Geometry::LineString(line)
                } else {
                    Geometry::MultiPoint(line)
                };
                (node, geometry)
            }
            GeometryKind::MultiLineString => {
                let mut lines = Vec::new();
                let mut nodes = Vec::new();
                for element in self.array_elements(id, "an array of line strings")? {
                    let (node, line) = self.positions(element)?;
                    nodes.push(node);
                    lines.push(line);
                }
                let node = self.retyped(id, NodeType::ARRAY, Vec::new(), &nodes)?;
                (node, Geometry::MultiLineString(lines))
            }
            GeometryKind::Polygon => {
                let (node, rings) = self.polygon(id, &[], &mut pending)?;
                (node, Geometry::Polygon(rings))
            }
            GeometryKind::MultiPolygon => {
                let mut polygons = Vec::new();
                let mut nodes = Vec::new();
                for (index, element) in self
                    .array_elements(id, "an array of polygons")?
                    .into_iter()
                    .enumerate()
                {
                    let (node, rings) = self.polygon(element, &[index], &mut pending)?;
                    nodes.push(node);
                    polygons.push(rings);
                }
                let node = self.retyped(id, NodeType::ARRAY, Vec::new(), &nodes)?;
                (node, Geometry::MultiPolygon(polygons))
            }
            _ => unreachable!("only the GeoJSON kinds reach here"),
        };
        Ok((node, geometry, pending))
    }

    /// A polygon's rings, each a `Ring` with its verdicts.
    fn polygon(
        &mut self,
        id: NodeId,
        path: &[usize],
        pending: &mut Vec<GeometryIssue>,
    ) -> Result<(NodeId, Vec<Vec<Position>>), GeoJsonError> {
        let mut rings = Vec::new();
        let mut nodes = Vec::new();
        for (index, element) in self
            .array_elements(id, "an array of rings")?
            .into_iter()
            .enumerate()
        {
            let mut positions = Vec::new();
            let mut children = Vec::new();
            for position in self.array_elements(element, "an array of positions")? {
                let (node, position) = self.position(position)?;
                children.push(node);
                positions.push(position);
            }
            let orientation = RingOrientation::of(&positions);
            // RFC 7946 §3.1.6: exterior rings counter-clockwise, holes clockwise.
            let expected = if index == 0 {
                RingOrientation::CounterClockwise
            } else {
                RingOrientation::Clockwise
            };
            let mut attributes = Vec::new();
            if !positions.is_empty() {
                attributes.push((
                    "closed".to_string(),
                    AttributeValue::Flag(positions[0].same_place(&positions[positions.len() - 1])),
                ));
                attributes.push((
                    "orientation".to_string(),
                    AttributeValue::Text(orientation.name().to_string()),
                ));
                // The 2008 specification states no winding rule, so its rings
                // carry their orientation and no verdict on it.
                if self.version == GeoJsonVersion::Rfc7946 {
                    attributes.push((
                        "orientation_ok".to_string(),
                        AttributeValue::Flag(orientation == expected),
                    ));
                }
                if self.version == GeoJsonVersion::Rfc7946 && orientation != expected {
                    pending.push(GeometryIssue::WrongOrientation {
                        path: [path, &[index]].concat(),
                        expected,
                        found: orientation,
                    });
                }
            }
            nodes.push(self.retyped(element, GeoNode::Ring.node_type(), attributes, &children)?);
            rings.push(positions);
        }
        let node = self.retyped(id, NodeType::ARRAY, Vec::new(), &nodes)?;
        Ok((node, rings))
    }

    /// An array of positions, kept as an `Array`.
    fn positions(&mut self, id: NodeId) -> Result<(NodeId, Vec<Position>), GeoJsonError> {
        let mut positions = Vec::new();
        let mut nodes = Vec::new();
        for element in self.array_elements(id, "an array of positions")? {
            let (node, position) = self.position(element)?;
            nodes.push(node);
            positions.push(position);
        }
        let node = self.retyped(id, NodeType::ARRAY, Vec::new(), &nodes)?;
        Ok((node, positions))
    }

    /// The numbers of an array, each checked to be a finite double.
    fn numbers(&self, id: NodeId, expected: &'static str) -> Result<Vec<Ordinate>, GeoJsonError> {
        self.array_elements(id, expected)?
            .into_iter()
            .map(|element| {
                if self.json.node(element).node_type != NodeType::NUMBER {
                    return Err(GeoJsonError::BadShape {
                        offset: self.offset(element),
                        expected: "a number",
                    });
                }
                match self.text(element).parse::<f64>() {
                    Ok(value) if value.is_finite() => Ok(Ordinate::new(value)),
                    _ => Err(GeoJsonError::BadNumber {
                        offset: self.offset(element),
                    }),
                }
            })
            .collect()
    }

    /// One position: two or three numbers, as RFC 7946 §3.1.1 allows, or four,
    /// which this reader takes as a height and a measure.
    fn position(&mut self, id: NodeId) -> Result<(NodeId, Position), GeoJsonError> {
        let expected = "a position of 2 to 4 numbers";
        let ordinates = self.numbers(id, expected)?;
        let dimension = match ordinates.len() {
            2 => uast_core::CoordinateDimension::Xy,
            3 => uast_core::CoordinateDimension::Xyz,
            4 => uast_core::CoordinateDimension::Xyzm,
            _ => {
                return Err(GeoJsonError::BadShape {
                    offset: self.offset(id),
                    expected,
                });
            }
        };
        let position =
            Position::of_ordinates(dimension, &ordinates).expect("the count matches the dimension");
        let mut children = Vec::new();
        for child in self.json.node(id).children.clone() {
            children.push(self.copy(child)?);
        }
        let node = self.retyped(id, GeoNode::Position.node_type(), Vec::new(), &children)?;
        Ok((node, position))
    }

    /// A `bbox`: 2n numbers, the low corner then the high one, with `contains_ok`
    /// when there are positions to check it against.
    fn envelope(&mut self, id: NodeId, positions: &[Position]) -> Result<NodeId, GeoJsonError> {
        let expected = "a bounding box of 4, 6 or 8 numbers";
        let numbers = self.numbers(id, expected)?;
        let dimension = match numbers.len() {
            4 => uast_core::CoordinateDimension::Xy,
            6 => uast_core::CoordinateDimension::Xyz,
            8 => uast_core::CoordinateDimension::Xyzm,
            _ => {
                return Err(GeoJsonError::BadShape {
                    offset: self.offset(id),
                    expected,
                });
            }
        };
        let half = numbers.len() / 2;
        let envelope = Envelope::new(
            Position::of_ordinates(dimension, &numbers[..half]).expect("half the numbers"),
            Position::of_ordinates(dimension, &numbers[half..]).expect("half the numbers"),
        )
        .expect("both corners share a dimension");
        let mut attributes = Vec::new();
        if !positions.is_empty() {
            attributes.push((
                "contains_ok".to_string(),
                AttributeValue::Flag(positions.iter().all(|p| envelope.contains(p))),
            ));
        }
        let mut children = Vec::new();
        for child in self.json.node(id).children.clone() {
            children.push(self.copy(child)?);
        }
        self.retyped(id, GeoNode::Envelope.node_type(), attributes, &children)
    }
}
