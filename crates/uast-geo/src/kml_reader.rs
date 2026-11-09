//! Walking a KML document for its features and geometry.

use crate::GeoXmlError;
use crate::geo_xml_reader::GeoXmlReader;
use uast_core::{GeoNode, Geometry, NodeId, Position};

pub(crate) struct Kml<'a> {
    pub(crate) reader: GeoXmlReader<'a>,
    pub(crate) namespace: Option<String>,
}

impl Kml<'_> {
    /// The element's local name, when it is in the document's KML namespace.
    pub(crate) fn kml_name(&self, element: NodeId) -> Option<&str> {
        let document = &self.reader.document;
        (document.namespace(element) == self.namespace.as_deref())
            .then(|| self.reader.local(element))
    }

    pub(crate) fn walk(&mut self, element: NodeId) -> Result<(), GeoXmlError> {
        for child in self.reader.document.child_elements(element) {
            match self.kml_name(child) {
                Some("Placemark") => self.reader.retype(child, GeoNode::Feature, Vec::new()),
                Some("Folder" | "Document") => {
                    self.reader
                        .retype(child, GeoNode::FeatureCollection, Vec::new())
                }
                _ => {}
            }
            if let Some(geometry) = self.geometry(child)? {
                self.reader
                    .geometry(child, geometry, Vec::new(), Vec::new());
            } else {
                self.walk(child)?;
            }
        }
        Ok(())
    }

    /// The geometry an element is, or `None` when it is not a geometry element.
    /// Parts of a geometry are re-typed here; the top one is left to the caller.
    pub(crate) fn geometry(&mut self, element: NodeId) -> Result<Option<Geometry>, GeoXmlError> {
        let geometry = match self.kml_name(element) {
            Some("Point") => {
                let positions = self.coordinates(element)?;
                if positions.len() > 1 {
                    return Err(GeoXmlError::BadCoordinates {
                        offset: self.reader.offset(element),
                    });
                }
                Geometry::Point(positions.into_iter().next())
            }
            Some("LineString") => Geometry::LineString(self.coordinates(element)?),
            Some("LinearRing") => {
                let ring = self.coordinates(element)?;
                Geometry::LineString(ring)
            }
            Some("Polygon") => Geometry::Polygon(self.polygon(element)?),
            Some("MultiGeometry") => {
                let mut parts = Vec::new();
                for child in self.reader.document.child_elements(element) {
                    if let Some(part) = self.geometry(child)? {
                        self.reader
                            .retype(child, GeoNode::Geometry(part.kind()), Vec::new());
                        parts.push(part);
                    }
                }
                Geometry::GeometryCollection(parts)
            }
            _ => return Ok(None),
        };
        Ok(Some(geometry))
    }

    pub(crate) fn polygon(&mut self, element: NodeId) -> Result<Vec<Vec<Position>>, GeoXmlError> {
        let mut rings = Vec::new();
        for boundary in ["outerBoundaryIs", "innerBoundaryIs"] {
            for child in self.reader.document.child_elements(element) {
                if self.kml_name(child) != Some(boundary) {
                    continue;
                }
                let ring = self
                    .reader
                    .document
                    .child_elements(child)
                    .into_iter()
                    .find(|&ring| self.kml_name(ring) == Some("LinearRing"))
                    .ok_or(GeoXmlError::MissingElement {
                        offset: self.reader.offset(child),
                        element: "LinearRing",
                    })?;
                let positions = self.coordinates(ring)?;
                self.reader.ring(ring, &positions);
                rings.push(positions);
            }
            if boundary == "outerBoundaryIs" && rings.is_empty() {
                return Err(GeoXmlError::MissingElement {
                    offset: self.reader.offset(element),
                    element: "outerBoundaryIs",
                });
            }
        }
        Ok(rings)
    }

    pub(crate) fn coordinates(&self, element: NodeId) -> Result<Vec<Position>, GeoXmlError> {
        let coordinates = self
            .reader
            .document
            .child_elements(element)
            .into_iter()
            .find(|&child| self.kml_name(child) == Some("coordinates"))
            .ok_or(GeoXmlError::MissingElement {
                offset: self.reader.offset(element),
                element: "coordinates",
            })?;
        self.reader.tuples(coordinates, Some((',', None)), None)
    }
}
