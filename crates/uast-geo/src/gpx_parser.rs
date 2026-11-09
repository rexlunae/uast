use crate::geo_xml_reader::GeoXmlReader;
use crate::gpx_reader::Gpx;
use crate::{GeoXml, GeoXmlError, GeoXmlFormat};
use serde::{Deserialize, Serialize};
use uast_core::{AttributeValue, CrsId, Geometry};
use uast_xml::XmlParser;

/// The namespaces a GPX root element may be in.
const NAMESPACES: [&str; 2] = [
    "http://www.topografix.com/GPX/1/1",
    "http://www.topografix.com/GPX/1/0",
];

/// A reader for GPX.
///
/// A waypoint (`wpt`) is a `Point`, a route (`rte`) a `LineString` of its
/// `rtept`s, and a track (`trk`) a `MultiLineString` with one line per
/// `trkseg`. Every point element is a `Position` read from its `lat` and `lon`
/// attributes — longitude first, as the model orders a geographic position —
/// with its `ele` as the height. Each point carries `range_ok`, whether its
/// latitude is within ±90° and its longitude within [-180°, 180°), the ranges
/// the GPX schema gives them. The CRS is WGS 84, written CRS84.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GpxParser;

impl GpxParser {
    /// Reads one GPX document.
    pub fn parse(source: &str) -> Result<GeoXml, GeoXmlError> {
        let document = XmlParser::read(source)?;
        let root = document.root_element();
        let namespace = document.namespace(root).map(str::to_string);
        if document.local_name(root) != Some("gpx")
            || !namespace
                .as_deref()
                .is_none_or(|namespace| NAMESPACES.contains(&namespace))
        {
            return Err(GeoXmlError::WrongRoot {
                expected: "a gpx element in a GPX namespace",
            });
        }
        let version = document
            .attribute_value(root, "version")
            .map(|v| v.into_owned());
        let mut gpx = Gpx {
            reader: GeoXmlReader::new(document),
            namespace,
        };
        for child in gpx.reader.document.child_elements(root) {
            let mut extra = Vec::new();
            let geometry = match gpx.name(child) {
                Some("wpt") => {
                    let (position, range_ok) = gpx.point(child)?;
                    extra.push(("range_ok".to_string(), AttributeValue::Flag(range_ok)));
                    Geometry::Point(Some(position))
                }
                Some("rte") => Geometry::LineString(gpx.points(child, "rtept")?),
                Some("trk") => {
                    let mut lines = Vec::new();
                    for segment in gpx.reader.document.child_elements(child) {
                        if gpx.name(segment) == Some("trkseg") {
                            lines.push(gpx.points(segment, "trkpt")?);
                        }
                    }
                    Geometry::MultiLineString(lines)
                }
                _ => continue,
            };
            gpx.reader.geometry(child, geometry, extra, Vec::new());
        }
        gpx.reader
            .finish(GeoXmlFormat::Gpx, version, Some(CrsId::crs84()))
    }
}

#[cfg(test)]
mod tests {
    use super::GpxParser;
    use crate::GeoXmlError;
    use uast_core::{AttributeValue, GeoNode, Geometry, Position};

    const SAMPLE: &str = r#"<?xml version="1.0"?>
<gpx version="1.1" creator="test" xmlns="http://www.topografix.com/GPX/1/1">
  <wpt lat="48.8584" lon="2.2945"><ele>35</ele><name>Eiffel Tower</name></wpt>
  <rte><rtept lat="1" lon="2"/><rtept lat="3" lon="4"/></rte>
  <trk>
    <trkseg><trkpt lat="10" lon="20"><ele>5.5</ele></trkpt><trkpt lat="11" lon="21"/></trkseg>
    <trkseg><trkpt lat="95" lon="180"/></trkseg>
  </trk>
</gpx>"#;

    #[test]
    fn waypoints_routes_and_tracks_are_read() {
        let gpx = GpxParser::parse(SAMPLE).unwrap();
        gpx.tree.check().unwrap();
        assert_eq!(gpx.version.as_deref(), Some("1.1"));
        assert_eq!(
            gpx.geometries[0].1,
            Geometry::Point(Some(Position::xyz(2.2945, 48.8584, 35.0)))
        );
        assert_eq!(
            gpx.geometries[1].1,
            Geometry::LineString(vec![Position::xy(2.0, 1.0), Position::xy(4.0, 3.0)])
        );
        let Geometry::MultiLineString(lines) = &gpx.geometries[2].1 else {
            panic!("a track");
        };
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0][0], Position::xyz(20.0, 10.0, 5.5));
        // The waypoint is a geometry, and carries its range verdict itself.
        let waypoint = gpx.geometries[0].0;
        assert_eq!(
            gpx.tree.node(waypoint).attribute("range_ok"),
            Some(&AttributeValue::Flag(true))
        );

        let positions: Vec<_> = gpx
            .tree
            .pre_order_ids()
            .into_iter()
            .filter(|&id| gpx.tree.node(id).node_type == GeoNode::Position.node_type())
            .collect();
        assert_eq!(positions.len(), 5);
        // The last point is out of range on both counts, and still read.
        assert_eq!(
            gpx.tree.node(positions[4]).attribute("range_ok"),
            Some(&AttributeValue::Flag(false))
        );
        assert_eq!(
            gpx.tree.node(positions[0]).attribute("range_ok"),
            Some(&AttributeValue::Flag(true))
        );
    }

    #[test]
    fn broken_points_are_refused() {
        assert!(matches!(
            GpxParser::parse(r#"<gpx><wpt lat="1"/></gpx>"#),
            Err(GeoXmlError::MissingElement { element: "lon", .. })
        ));
        assert!(matches!(
            GpxParser::parse(r#"<gpx><wpt lat="north" lon="1"/></gpx>"#),
            Err(GeoXmlError::BadCoordinates { .. })
        ));
        for bad in [
            r#"<gpx><wpt lat="NaN" lon="1"/></gpx>"#,
            r#"<gpx><rte><rtept lat="1" lon="inf"/></rte></gpx>"#,
            r#"<gpx><wpt lat="1" lon="1"><ele>-infinity</ele></wpt></gpx>"#,
        ] {
            assert!(
                matches!(
                    GpxParser::parse(bad),
                    Err(GeoXmlError::BadCoordinates { .. })
                ),
                "{bad}"
            );
        }
        assert!(matches!(
            GpxParser::parse(r#"<kml xmlns="http://www.opengis.net/kml/2.2"/>"#),
            Err(GeoXmlError::WrongRoot { .. })
        ));
    }
}
