//! Reading GPX points, routes and tracks.

use crate::GeoXmlError;
use crate::geo_xml_reader::{GeoXmlReader, finite};
use uast_core::{AttributeValue, GeoNode, NodeId, Position};

pub(crate) struct Gpx<'a> {
    pub(crate) reader: GeoXmlReader<'a>,
    pub(crate) namespace: Option<String>,
}

impl Gpx<'_> {
    pub(crate) fn name(&self, element: NodeId) -> Option<&str> {
        (self.reader.document.namespace(element) == self.namespace.as_deref())
            .then(|| self.reader.local(element))
    }

    pub(crate) fn points(
        &mut self,
        element: NodeId,
        name: &str,
    ) -> Result<Vec<Position>, GeoXmlError> {
        let mut positions = Vec::new();
        for child in self.reader.document.child_elements(element) {
            if self.name(child) == Some(name) {
                let (position, _) = self.point(child)?;
                positions.push(position);
            }
        }
        Ok(positions)
    }

    /// A point element's position and whether it is in range, re-typing it
    /// as a `Position` unless it is a waypoint, which is a geometry of its own
    /// and carries the verdict there.
    pub(crate) fn point(&mut self, element: NodeId) -> Result<(Position, bool), GeoXmlError> {
        let document = &self.reader.document;
        let bad = || GeoXmlError::BadCoordinates {
            offset: self.reader.offset(element),
        };
        let number = |name: &'static str| -> Result<f64, GeoXmlError> {
            let text =
                document
                    .attribute_value(element, name)
                    .ok_or(GeoXmlError::MissingElement {
                        offset: self.reader.offset(element),
                        element: name,
                    })?;
            finite(&text).ok_or_else(bad)
        };
        let lat = number("lat")?;
        let lon = number("lon")?;
        let elevation = document
            .child_elements(element)
            .into_iter()
            .find(|&child| self.name(child) == Some("ele"))
            .map(|ele| finite(&document.text(ele)).ok_or_else(bad))
            .transpose()?;
        let range_ok = (-90.0..=90.0).contains(&lat) && (-180.0..180.0).contains(&lon);
        if self.name(element) != Some("wpt") {
            self.reader.retype(
                element,
                GeoNode::Position,
                vec![("range_ok".to_string(), AttributeValue::Flag(range_ok))],
            );
        }
        let position = match elevation {
            Some(z) => Position::xyz(lon, lat, z),
            None => Position::xy(lon, lat),
        };
        Ok((position, range_ok))
    }
}
