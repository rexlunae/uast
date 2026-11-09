//! Walking a document for its GML geometry.

use crate::GeoXmlError;
use crate::geo_xml_reader::GeoXmlReader;
use crate::gml_parser::NAMESPACES;
use uast_core::{AttributeValue, CrsId, GeoNode, Geometry, NodeId, Position};

pub(crate) struct Gml<'a> {
    pub(crate) reader: GeoXmlReader<'a>,
    /// The GML namespace the document uses, once an element in it is seen.
    pub(crate) namespace: Option<&'static str>,
    pub(crate) crs: Option<CrsId>,
}

impl Gml<'_> {
    /// The element's local name, when it is in a GML namespace.
    pub(crate) fn gml_name(&mut self, element: NodeId) -> Option<&str> {
        let namespace = self.reader.document.namespace(element)?;
        let (known, _) = NAMESPACES.iter().find(|(known, _)| *known == namespace)?;
        self.namespace.get_or_insert(known);
        Some(self.reader.local(element))
    }

    pub(crate) fn children(&mut self, element: NodeId, names: &[&str]) -> Vec<NodeId> {
        self.reader
            .document
            .child_elements(element)
            .into_iter()
            .filter(|&child| {
                self.gml_name(child)
                    .is_some_and(|name| names.contains(&name))
            })
            .collect()
    }

    pub(crate) fn walk(&mut self, element: NodeId) -> Result<(), GeoXmlError> {
        if self.gml_name(element) == Some("Envelope") {
            self.envelope(element)?;
            return Ok(());
        }
        if let Some(geometry) = self.geometry(element, None)? {
            let mut extra = Vec::new();
            if let Some(crs) = self.srs(element) {
                extra.push(("crs".to_string(), AttributeValue::Text(crs.to_string())));
                self.crs.get_or_insert(crs);
            }
            self.reader.geometry(element, geometry, extra, Vec::new());
            return Ok(());
        }
        for child in self.reader.document.child_elements(element) {
            self.walk(child)?;
        }
        Ok(())
    }

    /// The CRS an element's `srsName` names, when it names one this crate knows.
    pub(crate) fn srs(&self, element: NodeId) -> Option<CrsId> {
        self.reader
            .document
            .attribute_value(element, "srsName")?
            .parse()
            .ok()
    }

    /// The `srsDimension` an element states, or the one it inherits; `None`
    /// when neither it nor an ancestor states one.
    pub(crate) fn dimension(&self, element: NodeId, inherited: Option<usize>) -> Option<usize> {
        self.reader
            .document
            .attribute_value(element, "srsDimension")
            .and_then(|value| value.trim().parse().ok())
            .filter(|dimension| (2..=3).contains(dimension))
            .or(inherited)
    }

    /// The geometry a GML element is, or `None` when it is not one. Parts are
    /// re-typed here; the top element is left to the caller.
    pub(crate) fn geometry(
        &mut self,
        element: NodeId,
        inherited: Option<usize>,
    ) -> Result<Option<Geometry>, GeoXmlError> {
        let Some(name) = self.gml_name(element).map(str::to_string) else {
            return Ok(None);
        };
        let dimension = self.dimension(element, inherited);
        let geometry = match name.as_str() {
            "Point" => {
                let positions = self.positions(element, dimension)?;
                if positions.len() > 1 {
                    return Err(GeoXmlError::BadCoordinates {
                        offset: self.reader.offset(element),
                    });
                }
                Geometry::Point(positions.into_iter().next())
            }
            "LineString" | "LinearRing" => {
                Geometry::LineString(self.positions(element, dimension)?)
            }
            "Polygon" => Geometry::Polygon(self.polygon(element, dimension)?),
            "MultiPoint" => {
                let mut points = Vec::new();
                for part in self.parts(element, &["pointMember", "pointMembers"], dimension)? {
                    match part {
                        Geometry::Point(Some(point)) => points.push(point),
                        _ => return Err(self.wrong_member(element)),
                    }
                }
                Geometry::MultiPoint(points)
            }
            "MultiLineString" => {
                let mut lines = Vec::new();
                for part in self.parts(element, &["lineStringMember"], dimension)? {
                    match part {
                        Geometry::LineString(line) => lines.push(line),
                        _ => return Err(self.wrong_member(element)),
                    }
                }
                Geometry::MultiLineString(lines)
            }
            "MultiPolygon" => {
                let mut polygons = Vec::new();
                for part in self.parts(element, &["polygonMember"], dimension)? {
                    match part {
                        Geometry::Polygon(rings) => polygons.push(rings),
                        _ => return Err(self.wrong_member(element)),
                    }
                }
                Geometry::MultiPolygon(polygons)
            }
            "MultiCurve" => Geometry::MultiCurve(self.parts(
                element,
                &["curveMember", "curveMembers"],
                dimension,
            )?),
            "MultiSurface" => Geometry::MultiSurface(self.parts(
                element,
                &["surfaceMember", "surfaceMembers"],
                dimension,
            )?),
            "MultiGeometry" => Geometry::GeometryCollection(self.parts(
                element,
                &["geometryMember", "geometryMembers"],
                dimension,
            )?),
            _ => return Ok(None),
        };
        Ok(Some(geometry))
    }

    pub(crate) fn wrong_member(&self, element: NodeId) -> GeoXmlError {
        GeoXmlError::MissingElement {
            offset: self.reader.offset(element),
            element: "a member of the collection's kind",
        }
    }

    /// The geometries inside a collection's member elements, each re-typed.
    pub(crate) fn parts(
        &mut self,
        element: NodeId,
        members: &[&str],
        dimension: Option<usize>,
    ) -> Result<Vec<Geometry>, GeoXmlError> {
        let mut parts = Vec::new();
        for member in self.children(element, members) {
            for child in self.reader.document.child_elements(member) {
                let Some(part) = self.geometry(child, dimension)? else {
                    continue;
                };
                // A member may name its own CRS, which holds for it alone: the
                // document's CRS is the first a top-level geometry names.
                let mut extra = Vec::new();
                if let Some(crs) = self.srs(child) {
                    extra.push(("crs".to_string(), AttributeValue::Text(crs.to_string())));
                }
                self.reader
                    .retype(child, GeoNode::Geometry(part.kind()), extra);
                parts.push(part);
            }
        }
        Ok(parts)
    }

    pub(crate) fn polygon(
        &mut self,
        element: NodeId,
        dimension: Option<usize>,
    ) -> Result<Vec<Vec<Position>>, GeoXmlError> {
        // Holes without an outer boundary would read as the exterior.
        if self
            .children(element, &["exterior", "outerBoundaryIs"])
            .is_empty()
            && !self
                .children(element, &["interior", "innerBoundaryIs"])
                .is_empty()
        {
            return Err(GeoXmlError::MissingElement {
                offset: self.reader.offset(element),
                element: "exterior",
            });
        }
        let mut rings = Vec::new();
        for boundaries in [
            &["exterior", "outerBoundaryIs"][..],
            &["interior", "innerBoundaryIs"][..],
        ] {
            for boundary in self.children(element, boundaries) {
                let ring = self
                    .children(boundary, &["LinearRing"])
                    .into_iter()
                    .next()
                    .ok_or(GeoXmlError::MissingElement {
                        offset: self.reader.offset(boundary),
                        element: "LinearRing",
                    })?;
                let dimension = self.dimension(ring, dimension);
                let positions = self.positions(ring, dimension)?;
                self.reader.ring(ring, &positions);
                rings.push(positions);
            }
        }
        Ok(rings)
    }

    /// The positions of a point, line or ring: a `posList`, `pos` elements, or
    /// GML 2's `coordinates`.
    pub(crate) fn positions(
        &mut self,
        element: NodeId,
        dimension: Option<usize>,
    ) -> Result<Vec<Position>, GeoXmlError> {
        if let Some(list) = self.children(element, &["posList"]).into_iter().next() {
            let dimension = self.dimension(list, dimension).unwrap_or(2);
            return self.reader.tuples(list, None, Some(dimension));
        }
        let pos = self.children(element, &["pos"]);
        if !pos.is_empty() {
            let mut positions = Vec::new();
            // Each `pos` is one position, of the stated dimension when one is.
            for pos in pos {
                let dimension = self.dimension(pos, dimension);
                let one = self.reader.tuples(pos, None, dimension)?;
                if one.len() != 1 {
                    return Err(GeoXmlError::BadCoordinates {
                        offset: self.reader.offset(pos),
                    });
                }
                positions.extend(one);
            }
            return Ok(positions);
        }
        if let Some(coordinates) = self.children(element, &["coordinates"]).into_iter().next() {
            let separator = self
                .reader
                .document
                .attribute_value(coordinates, "cs")
                .and_then(|cs| cs.chars().next())
                .unwrap_or(',');
            let tuple_separator = self
                .reader
                .document
                .attribute_value(coordinates, "ts")
                .and_then(|ts| ts.chars().next());
            return self
                .reader
                .tuples(coordinates, Some((separator, tuple_separator)), None);
        }
        // An empty point or line: GML writes it with no coordinates at all.
        Ok(Vec::new())
    }

    pub(crate) fn envelope(&mut self, element: NodeId) -> Result<(), GeoXmlError> {
        let mut extra = Vec::new();
        if let Some(crs) = self.srs(element) {
            extra.push(("crs".to_string(), AttributeValue::Text(crs.to_string())));
        }
        for corner in self.children(element, &["lowerCorner", "upperCorner"]) {
            self.reader.tuples(corner, None, None)?;
            self.reader.retype(corner, GeoNode::Position, Vec::new());
        }
        self.reader.retype(element, GeoNode::Envelope, extra);
        Ok(())
    }
}
