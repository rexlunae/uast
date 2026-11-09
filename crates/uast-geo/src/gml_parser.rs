use crate::geo_xml_reader::GeoXmlReader;
use crate::gml_reader::Gml;
use crate::{GeoXml, GeoXmlError, GeoXmlFormat};
use serde::{Deserialize, Serialize};
use uast_xml::XmlParser;

/// The GML namespaces, with the version each names when it names one: the
/// unversioned namespace serves GML 2 and 3.1 alike.
pub(crate) const NAMESPACES: [(&str, Option<&str>); 2] = [
    ("http://www.opengis.net/gml/3.2", Some("3.2")),
    ("http://www.opengis.net/gml", None),
];

/// A reader for GML's simple-features geometry, wherever it sits in a document.
///
/// GML is mostly embedded — in a WFS response, a CityGML model, a metadata
/// record — so the reader walks the whole document and reads each outermost
/// GML geometry element it finds: `Point`, `LineString`, `LinearRing`,
/// `Polygon`, `MultiPoint`, `MultiLineString`, `MultiCurve`, `MultiPolygon`,
/// `MultiSurface` and `MultiGeometry`, with their coordinates in `pos`,
/// `posList` (grouped by `srsDimension`, 2 when unstated) or GML 2's
/// `coordinates`. An `Envelope` becomes an `Envelope` node. Ordinates are kept
/// in the order written, which is the CRS's own axis order: `EPSG:4326` is
/// latitude first. A geometry's `srsName` is read into a `CrsId` and set as its
/// `crs` attribute when it names one; rings carry `closed` and `orientation`.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GmlParser;

impl GmlParser {
    /// Reads the GML geometry in one document.
    pub fn parse(source: &str) -> Result<GeoXml, GeoXmlError> {
        let document = XmlParser::read(source)?;
        let root = document.root_element();
        let mut gml = Gml {
            reader: GeoXmlReader::new(document),
            namespace: None,
            crs: None,
        };
        gml.walk(root)?;
        let Some(namespace) = gml.namespace else {
            return Err(GeoXmlError::WrongRoot {
                expected: "a document with GML elements",
            });
        };
        let version = NAMESPACES
            .iter()
            .find(|(known, _)| *known == namespace)
            .and_then(|(_, version)| version.map(str::to_string));
        let crs = gml.crs;
        gml.reader.finish(GeoXmlFormat::Gml, version, crs)
    }
}

#[cfg(test)]
mod tests {
    use super::GmlParser;
    use crate::GeoXmlError;
    use uast_core::{AttributeValue, CrsId, GeoNode, Geometry, GeometryKind, Position};

    /// A WFS-style collection with GML 3.2 geometry in it.
    const SAMPLE: &str = r#"<wfs:FeatureCollection xmlns:wfs="http://www.opengis.net/wfs/2.0"
    xmlns:gml="http://www.opengis.net/gml/3.2" xmlns:app="urn:example">
  <wfs:boundedBy><gml:Envelope srsName="urn:ogc:def:crs:EPSG::4326">
    <gml:lowerCorner>48 2</gml:lowerCorner><gml:upperCorner>49 3</gml:upperCorner>
  </gml:Envelope></wfs:boundedBy>
  <wfs:member><app:Tower>
    <app:location><gml:Point gml:id="p1" srsName="urn:ogc:def:crs:EPSG::4326">
      <gml:pos>48.8584 2.2945</gml:pos>
    </gml:Point></app:location>
  </app:Tower></wfs:member>
  <wfs:member><app:Park>
    <app:shape><gml:Polygon srsName="http://www.opengis.net/def/crs/EPSG/0/32631" srsDimension="3">
      <gml:exterior><gml:LinearRing>
        <gml:posList>0 0 1 10 0 1 10 10 1 0 10 1 0 0 1</gml:posList>
      </gml:LinearRing></gml:exterior>
    </gml:Polygon></app:shape>
  </app:Park></wfs:member>
  <wfs:member><app:Roads>
    <app:lines><gml:MultiCurve>
      <gml:curveMember><gml:LineString><gml:posList>0 0 1 1</gml:posList></gml:LineString></gml:curveMember>
      <gml:curveMember><gml:LineString><gml:pos>2 2</gml:pos><gml:pos>3 3</gml:pos></gml:LineString></gml:curveMember>
    </gml:MultiCurve></app:lines>
  </app:Roads></wfs:member>
</wfs:FeatureCollection>"#;

    #[test]
    fn embedded_geometry_is_found_and_read() {
        let gml = GmlParser::parse(SAMPLE).unwrap();
        gml.tree.check().unwrap();
        assert_eq!(gml.version.as_deref(), Some("3.2"));
        assert_eq!(gml.crs, Some(CrsId::epsg(4326)));
        assert_eq!(gml.geometries.len(), 3);
        // Latitude first, as EPSG:4326 orders its axes and the file wrote it.
        assert_eq!(
            gml.geometries[0].1,
            Geometry::Point(Some(Position::xy(48.8584, 2.2945)))
        );
        let Geometry::Polygon(rings) = &gml.geometries[1].1 else {
            panic!("a polygon");
        };
        assert_eq!(rings[0][1], Position::xyz(10.0, 0.0, 1.0));
        assert_eq!(
            gml.tree.node(gml.geometries[1].0).attribute("crs"),
            Some(&AttributeValue::Text(CrsId::epsg(32631).to_string()))
        );
        let Geometry::MultiCurve(parts) = &gml.geometries[2].1 else {
            panic!("a multicurve");
        };
        assert_eq!(parts.len(), 2);
        assert!(gml.issues.is_empty(), "{:?}", gml.issues);

        let count = |kind: GeoNode| {
            gml.tree
                .pre_order_ids()
                .into_iter()
                .filter(|&id| gml.tree.node(id).node_type == kind.node_type())
                .count()
        };
        assert_eq!(count(GeoNode::Envelope), 1);
        assert_eq!(count(GeoNode::Ring), 1);
        assert_eq!(count(GeoNode::Geometry(GeometryKind::LineString)), 2);
    }

    #[test]
    fn gml_2_coordinates_are_read() {
        let source = r#"<gml:MultiPolygon xmlns:gml="http://www.opengis.net/gml" srsName="EPSG:4326">
          <gml:polygonMember><gml:Polygon><gml:outerBoundaryIs><gml:LinearRing>
            <gml:coordinates>0,0 0,1 1,1 0,0</gml:coordinates>
          </gml:LinearRing></gml:outerBoundaryIs></gml:Polygon></gml:polygonMember>
        </gml:MultiPolygon>"#;
        let gml = GmlParser::parse(source).unwrap();
        assert_eq!(gml.version, None);
        assert_eq!(
            gml.geometries[0].1,
            Geometry::MultiPolygon(vec![vec![vec![
                Position::xy(0.0, 0.0),
                Position::xy(0.0, 1.0),
                Position::xy(1.0, 1.0),
                Position::xy(0.0, 0.0),
            ]]])
        );
    }

    #[test]
    fn a_tuple_separator_is_honoured() {
        let source = r#"<gml:LineString xmlns:gml="http://www.opengis.net/gml"><gml:coordinates cs="," ts=";">1,2;3,4</gml:coordinates></gml:LineString>"#;
        let gml = GmlParser::parse(source).unwrap();
        assert_eq!(
            gml.geometries[0].1,
            Geometry::LineString(vec![Position::xy(1.0, 2.0), Position::xy(3.0, 4.0)])
        );
    }

    #[test]
    fn a_member_keeps_its_own_crs() {
        let source = r#"<gml:MultiGeometry xmlns:gml="http://www.opengis.net/gml/3.2" srsName="EPSG:4326">
          <gml:geometryMember><gml:Point srsName="EPSG:3857"><gml:pos>1 2</gml:pos></gml:Point></gml:geometryMember>
        </gml:MultiGeometry>"#;
        let gml = GmlParser::parse(source).unwrap();
        gml.tree.check().unwrap();
        assert_eq!(gml.crs, Some(CrsId::epsg(4326)));
        let point = gml
            .tree
            .pre_order_ids()
            .into_iter()
            .find(|&id| {
                gml.tree.node(id).node_type == GeoNode::Geometry(GeometryKind::Point).node_type()
            })
            .unwrap();
        assert_eq!(
            gml.tree.node(point).attribute("crs"),
            Some(&AttributeValue::Text(CrsId::epsg(3857).to_string()))
        );
        assert_eq!(
            gml.tree.node(gml.geometries[0].0).attribute("crs"),
            Some(&AttributeValue::Text(CrsId::epsg(4326).to_string()))
        );
    }

    #[test]
    fn broken_geometry_is_refused() {
        let holes_only = r#"<gml:Polygon xmlns:gml="http://www.opengis.net/gml/3.2"><gml:interior><gml:LinearRing><gml:posList>0 0 1 0 1 1 0 0</gml:posList></gml:LinearRing></gml:interior></gml:Polygon>"#;
        assert!(matches!(
            GmlParser::parse(holes_only),
            Err(GeoXmlError::MissingElement {
                element: "exterior",
                ..
            })
        ));
        // A stated third dimension is required of every `pos`.
        let short = r#"<gml:Point xmlns:gml="http://www.opengis.net/gml/3.2" srsDimension="3"><gml:pos>1 2</gml:pos></gml:Point>"#;
        assert!(matches!(
            GmlParser::parse(short),
            Err(GeoXmlError::BadCoordinates { .. })
        ));
        assert!(matches!(
            GmlParser::parse("<doc/>"),
            Err(GeoXmlError::WrongRoot { .. })
        ));
        let odd = r#"<gml:LineString xmlns:gml="http://www.opengis.net/gml/3.2"><gml:posList>1 2 3</gml:posList></gml:LineString>"#;
        assert!(matches!(
            GmlParser::parse(odd),
            Err(GeoXmlError::BadCoordinates { .. })
        ));
        let open = r#"<gml:Polygon xmlns:gml="http://www.opengis.net/gml/3.2"><gml:exterior/></gml:Polygon>"#;
        assert!(matches!(
            GmlParser::parse(open),
            Err(GeoXmlError::MissingElement {
                element: "LinearRing",
                ..
            })
        ));
    }
}
