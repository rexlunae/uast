use crate::geo_xml_reader::GeoXmlReader;
use crate::kml_reader::Kml;
use crate::{GeoXml, GeoXmlError, GeoXmlFormat};
use serde::{Deserialize, Serialize};
use uast_core::CrsId;
use uast_xml::XmlParser;

/// The namespaces a KML root element may be in, with the version each names.
const NAMESPACES: [(&str, &str); 4] = [
    ("http://www.opengis.net/kml/2.2", "2.2"),
    ("http://earth.google.com/kml/2.2", "2.2"),
    ("http://earth.google.com/kml/2.1", "2.1"),
    ("http://earth.google.com/kml/2.0", "2.0"),
];

/// A reader for KML's geometry.
///
/// Every `Placemark` becomes a `Feature` and every `Folder` or `Document` a
/// `FeatureCollection`. The geometry elements — `Point`, `LineString`,
/// `LinearRing`, `Polygon` and `MultiGeometry` — become geometries, read from
/// their `coordinates` (`lon,lat[,alt]` tuples), with each ring carrying
/// `closed` and `orientation`. A `MultiGeometry` is a `GeometryCollection`.
/// KML's CRS is always longitude, latitude and height above the WGS 84
/// ellipsoid: CRS84. Elements of other namespaces (`gx:Track`) are left as XML.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KmlParser;

impl KmlParser {
    /// Reads one KML document.
    pub fn parse(source: &str) -> Result<GeoXml, GeoXmlError> {
        let document = XmlParser::read(source)?;
        let root = document.root_element();
        let namespace = document.namespace(root).map(str::to_string);
        let version = match namespace.as_deref() {
            None => None,
            Some(namespace) => Some(
                NAMESPACES
                    .iter()
                    .find(|(known, _)| *known == namespace)
                    .map(|(_, version)| version.to_string())
                    .ok_or(GeoXmlError::WrongRoot {
                        expected: "a kml element in a KML namespace",
                    })?,
            ),
        };
        if document.local_name(root) != Some("kml") {
            return Err(GeoXmlError::WrongRoot {
                expected: "a kml element in a KML namespace",
            });
        }
        let mut reader = Kml {
            reader: GeoXmlReader::new(document),
            namespace,
        };
        reader.walk(root)?;
        reader
            .reader
            .finish(GeoXmlFormat::Kml, version, Some(CrsId::crs84()))
    }
}

#[cfg(test)]
mod tests {
    use super::KmlParser;
    use crate::{GeoXmlError, GeoXmlFormat};
    use uast_core::{AttributeValue, GeoNode, Geometry, GeometryIssue, GeometryKind, Position};

    const SAMPLE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<kml xmlns="http://www.opengis.net/kml/2.2" xmlns:gx="http://www.google.com/kml/ext/2.2">
  <Document>
    <name>Paris</name>
    <Placemark>
      <name>Eiffel Tower</name>
      <Point><coordinates>2.2945,48.8584,0</coordinates></Point>
    </Placemark>
    <Folder>
      <Placemark>
        <name>Champ de Mars</name>
        <Polygon>
          <outerBoundaryIs><LinearRing><coordinates>
            2.29,48.85 2.30,48.85 2.30,48.86 2.29,48.86 2.29,48.85
          </coordinates></LinearRing></outerBoundaryIs>
          <innerBoundaryIs><LinearRing><coordinates>
            2.295,48.855 2.296,48.855 2.296,48.856 2.295,48.855
          </coordinates></LinearRing></innerBoundaryIs>
        </Polygon>
      </Placemark>
      <Placemark>
        <MultiGeometry>
          <LineString><coordinates>0,0 1,1</coordinates></LineString>
          <Point><coordinates>3,4</coordinates></Point>
        </MultiGeometry>
      </Placemark>
      <Placemark><gx:Track><gx:coord>1 2 3</gx:coord></gx:Track></Placemark>
    </Folder>
  </Document>
</kml>"#;

    #[test]
    fn placemarks_and_geometries_are_read() {
        let kml = KmlParser::parse(SAMPLE).unwrap();
        kml.tree.check().unwrap();
        assert_eq!(kml.format, GeoXmlFormat::Kml);
        assert_eq!(kml.version.as_deref(), Some("2.2"));
        assert_eq!(
            kml.geometries[0].1,
            Geometry::Point(Some(Position::xyz(2.2945, 48.8584, 0.0)))
        );
        let Geometry::Polygon(rings) = &kml.geometries[1].1 else {
            panic!("a polygon");
        };
        assert_eq!(rings.len(), 2);
        assert_eq!(kml.geometries[2].1.kind(), GeometryKind::GeometryCollection);
        assert_eq!(kml.geometries.len(), 3);

        let count = |kind: GeoNode| {
            kml.tree
                .pre_order_ids()
                .into_iter()
                .filter(|&id| kml.tree.node(id).node_type == kind.node_type())
                .count()
        };
        assert_eq!(count(GeoNode::Feature), 4);
        assert_eq!(count(GeoNode::FeatureCollection), 2);
        assert_eq!(count(GeoNode::Ring), 2);
        assert_eq!(count(GeoNode::Geometry(GeometryKind::LineString)), 1);

        // The re-typed element still says what it was in the XML.
        let point = kml.geometries[0].0;
        assert_eq!(
            kml.tree.node(point).attribute("element"),
            Some(&AttributeValue::Text("Point".to_string()))
        );
        // The tree still covers every byte: the tokens rebuild the document.
        let mut text = String::new();
        for id in kml.tree.pre_order_ids() {
            let node = kml.tree.node(id);
            if node.children.is_empty() {
                text.push_str(&SAMPLE[node.span.start as usize..node.span.end as usize]);
            }
        }
        assert_eq!(text, SAMPLE);
    }

    #[test]
    fn an_open_ring_is_read_with_its_issue() {
        // The inner ring above is closed; this one is not.
        let source = SAMPLE.replace("2.296,48.856 2.295,48.855", "2.296,48.856 2.2951,48.855");
        let kml = KmlParser::parse(&source).unwrap();
        assert!(
            kml.issues
                .iter()
                .any(|issue| matches!(issue.issue, GeometryIssue::RingNotClosed { .. }))
        );
    }

    #[test]
    fn other_documents_are_refused() {
        assert!(matches!(
            KmlParser::parse(r#"<gpx xmlns="http://www.topografix.com/GPX/1/1"/>"#),
            Err(GeoXmlError::WrongRoot { .. })
        ));
        assert!(matches!(
            KmlParser::parse(r#"<kml xmlns="urn:other"/>"#),
            Err(GeoXmlError::WrongRoot { .. })
        ));
        assert!(matches!(
            KmlParser::parse(
                "<kml><Placemark><Point><coordinates>1,x</coordinates></Point></Placemark></kml>"
            ),
            Err(GeoXmlError::BadCoordinates { .. })
        ));
        assert!(matches!(
            KmlParser::parse(
                "<kml><Placemark><Point><coordinates>1,NaN</coordinates></Point></Placemark></kml>"
            ),
            Err(GeoXmlError::BadCoordinates { .. })
        ));
        assert!(matches!(
            KmlParser::parse(
                "<kml><Placemark><Point><coordinates>1,2 3,4</coordinates></Point></Placemark></kml>"
            ),
            Err(GeoXmlError::BadCoordinates { .. })
        ));
        assert!(matches!(
            KmlParser::parse("<kml><Point/></kml>"),
            Err(GeoXmlError::MissingElement {
                element: "coordinates",
                ..
            })
        ));
        assert!(matches!(
            KmlParser::parse("<kml>"),
            Err(GeoXmlError::Xml(_))
        ));
    }
}
