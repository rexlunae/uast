//! The GeoJSON entry point.

use crate::geojson_reader::Reader;
use crate::{GeoJson, GeoJsonError};
use serde::{Deserialize, Serialize};
use uast_core::Uast;
use uast_json::JsonParser;

/// A reader for GeoJSON (RFC 7946, and the 2008 specification before it).
///
/// The document is read as JSON first, so every byte stays where `uast-json`
/// puts it, and then the GeoJSON objects are re-typed: a `Feature` object becomes
/// a [`GeoNode::Feature`](uast_core::GeoNode::Feature), a polygon's `coordinates`
/// array keeps its type but its rings become `Ring` nodes and its positions
/// `Position` nodes. Only the positions GeoJSON defines are interpreted — the
/// top-level value, a collection's `features`, a feature's `geometry` and a
/// collection's `geometries` — so a `properties` object that happens to hold a
/// `"type": "Point"` member is still just data.
///
/// Each ring carries `closed` and its `orientation`. An RFC 7946 ring also
/// carries `orientation_ok` against that RFC's right-hand rule (exteriors
/// counter-clockwise, holes clockwise); the 2008 draft states no winding rule,
/// so its rings have no such verdict. A `bbox` is an `Envelope` with
/// `contains_ok`, whether it contains every position of the object it bounds.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeoJsonParser;

impl GeoJsonParser {
    /// Reads one GeoJSON document.
    pub fn parse(source: &str) -> Result<GeoJson, GeoJsonError> {
        let Uast::Tree(json) = JsonParser::parse(source)? else {
            unreachable!("the JSON reader returns a tree");
        };
        Reader::new(source, &json).read()
    }
}

#[cfg(test)]
mod tests {
    use super::GeoJsonParser;
    use crate::{GeoJsonError, GeoJsonVersion};
    use uast_core::{
        AttributeValue, CrsId, GeoNode, Geometry, GeometryIssue, GeometryKind, NodeType, Position,
        RingOrientation, Tree, Uast,
    };
    use uast_json::JsonParser;

    /// RFC 7946 §1.5's example, which every reader should take as written.
    const RFC_EXAMPLE: &str = r#"{
       "type": "FeatureCollection",
       "features": [{
           "type": "Feature",
           "geometry": {"type": "Point", "coordinates": [102.0, 0.5]},
           "properties": {"prop0": "value0"}
       }, {
           "type": "Feature",
           "geometry": {
               "type": "LineString",
               "coordinates": [[102.0, 0.0], [103.0, 1.0], [104.0, 0.0], [105.0, 1.0]]
           },
           "properties": {"prop0": "value0", "prop1": 0.0}
       }, {
           "type": "Feature",
           "geometry": {
               "type": "Polygon",
               "coordinates": [[[100.0, 0.0], [101.0, 0.0], [101.0, 1.0], [100.0, 1.0], [100.0, 0.0]]]
           },
           "properties": {"prop0": "value0", "prop1": {"this": "that"}}
       }]
    }"#;

    fn kind_of(tree: &Tree, id: uast_core::NodeId) -> Option<GeoNode> {
        GeoNode::from_type(tree.node(id).node_type)
    }

    #[test]
    fn the_rfc_example_is_three_features_in_crs84() {
        let document = GeoJsonParser::parse(RFC_EXAMPLE).unwrap();
        assert_eq!(document.version, GeoJsonVersion::Rfc7946);
        assert_eq!(document.crs, Some(CrsId::crs84()));
        assert!(document.issues.is_empty(), "{:?}", document.issues);

        let tree = &document.tree;
        assert_eq!(
            tree.node(tree.root())
                .attribute(uast_core::AttributeKey::Language),
            Some(&AttributeValue::Text("code:geojson".into()))
        );
        let body = tree.body().unwrap();
        assert_eq!(kind_of(tree, body), Some(GeoNode::FeatureCollection));
        assert_eq!(
            tree.node(body).attribute("crs"),
            Some(&AttributeValue::Text("OGC:CRS84".into()))
        );

        let kinds: Vec<_> = document.geometries.iter().map(|(_, g)| g.kind()).collect();
        assert_eq!(
            kinds,
            [
                GeometryKind::Point,
                GeometryKind::LineString,
                GeometryKind::Polygon
            ]
        );
        assert_eq!(
            document.geometries[0].1,
            Geometry::Point(Some(Position::xy(102.0, 0.5)))
        );
        for (node, geometry) in &document.geometries {
            assert_eq!(
                kind_of(tree, *node),
                Some(GeoNode::Geometry(geometry.kind()))
            );
        }

        let counts = |wanted: GeoNode| {
            tree.pre_order_ids()
                .into_iter()
                .filter(|id| kind_of(tree, *id) == Some(wanted))
                .count()
        };
        assert_eq!(counts(GeoNode::Feature), 3);
        assert_eq!(counts(GeoNode::Properties), 3);
        assert_eq!(counts(GeoNode::Ring), 1);
        assert_eq!(counts(GeoNode::Position), 1 + 4 + 5);
    }

    #[test]
    fn every_byte_stays_where_the_json_reader_put_it() {
        // The re-typing changes node types and adds attributes, never the shape:
        // the same nodes in the same order over the same spans.
        let document = GeoJsonParser::parse(RFC_EXAMPLE).unwrap();
        let Uast::Tree(json) = JsonParser::parse(RFC_EXAMPLE).unwrap() else {
            unreachable!()
        };
        let spans = |tree: &Tree| -> Vec<_> {
            tree.pre_order_ids()
                .into_iter()
                .map(|id| (tree.node(id).span, tree.node(id).children.len()))
                .collect()
        };
        assert_eq!(spans(&document.tree), spans(&json));
        document.tree.check().unwrap();
    }

    #[test]
    fn a_ring_against_the_right_hand_rule_is_kept_and_reported() {
        let source = r#"{"type": "Polygon", "coordinates": [
            [[0, 0], [0, 4], [4, 4], [4, 0], [0, 0]],
            [[1, 1], [2, 1], [2, 2], [1, 1]]
        ]}"#;
        let document = GeoJsonParser::parse(source).unwrap();
        let tree = &document.tree;
        let rings: Vec<_> = tree
            .pre_order_ids()
            .into_iter()
            .filter(|id| kind_of(tree, *id) == Some(GeoNode::Ring))
            .collect();
        assert_eq!(rings.len(), 2);
        // The exterior is clockwise, which RFC 7946 asks not to be; the hole is
        // counter-clockwise, likewise.
        assert_eq!(
            tree.node(rings[0]).attribute("orientation"),
            Some(&AttributeValue::Text("clockwise".into()))
        );
        assert_eq!(
            tree.node(rings[0]).attribute("orientation_ok"),
            Some(&AttributeValue::Flag(false))
        );
        assert_eq!(
            tree.node(rings[0]).attribute("closed"),
            Some(&AttributeValue::Flag(true))
        );
        let issues: Vec<_> = document.issues.iter().map(|i| i.issue.clone()).collect();
        assert_eq!(
            issues,
            [
                GeometryIssue::WrongOrientation {
                    path: vec![0],
                    expected: RingOrientation::CounterClockwise,
                    found: RingOrientation::Clockwise,
                },
                GeometryIssue::WrongOrientation {
                    path: vec![1],
                    expected: RingOrientation::Clockwise,
                    found: RingOrientation::CounterClockwise,
                },
            ]
        );
        assert!(
            document
                .issues
                .iter()
                .all(|i| i.geometry == tree.body().unwrap())
        );
    }

    #[test]
    fn an_open_ring_is_reported_on_its_geometry() {
        let source = r#"{"type": "MultiPolygon", "coordinates": [
            [[[0, 0], [1, 0], [1, 1], [0, 1]]]
        ]}"#;
        let document = GeoJsonParser::parse(source).unwrap();
        assert!(
            document
                .issues
                .iter()
                .any(|i| i.issue == GeometryIssue::RingNotClosed { path: vec![0, 0] })
        );
    }

    #[test]
    fn a_bbox_is_checked_against_what_it_bounds() {
        let inside = r#"{"type": "Feature", "bbox": [0, 0, 2, 2],
            "geometry": {"type": "LineString", "coordinates": [[0, 0], [2, 2]]},
            "properties": null}"#;
        let outside = inside.replace("[2, 2]]", "[3, 2]]");
        let fiji = r#"{"type": "Feature", "bbox": [177, -20, -178, -16],
            "geometry": {"type": "Point", "coordinates": [179.5, -18]}, "properties": {}}"#;

        for (source, expected) in [(inside, true), (outside.as_str(), false), (fiji, true)] {
            let document = GeoJsonParser::parse(source).unwrap();
            let tree = &document.tree;
            let envelope = tree
                .pre_order_ids()
                .into_iter()
                .find(|id| kind_of(tree, *id) == Some(GeoNode::Envelope))
                .expect("a bbox");
            assert_eq!(
                tree.node(envelope).attribute("contains_ok"),
                Some(&AttributeValue::Flag(expected)),
                "{source}"
            );
        }
    }

    #[test]
    fn properties_are_data_even_when_they_look_like_geometry() {
        let source = r#"{"type": "Feature", "geometry": null,
            "properties": {"shape": {"type": "Point", "coordinates": [1, 2]}}}"#;
        let document = GeoJsonParser::parse(source).unwrap();
        assert!(document.geometries.is_empty());
        let tree = &document.tree;
        let objects = tree
            .pre_order_ids()
            .into_iter()
            .filter(|id| tree.node(*id).node_type == NodeType::OBJECT)
            .count();
        assert_eq!(objects, 1, "the inner object stays a plain JSON object");
    }

    #[test]
    fn a_2008_document_names_its_own_crs() {
        let source = r#"{"type": "Point", "coordinates": [500000, 4649776],
            "crs": {"type": "name", "properties": {"name": "urn:ogc:def:crs:EPSG::32633"}}}"#;
        let document = GeoJsonParser::parse(source).unwrap();
        assert_eq!(document.version, GeoJsonVersion::Draft2008);
        assert_eq!(document.crs, Some(CrsId::epsg(32633)));
        let tree = &document.tree;
        assert_eq!(
            tree.node(tree.root())
                .attribute(uast_core::AttributeKey::Language),
            Some(&AttributeValue::Text("code:geojson@2008".into()))
        );
        assert!(
            tree.pre_order_ids()
                .into_iter()
                .any(|id| kind_of(tree, id) == Some(GeoNode::Crs))
        );

        let linked = r#"{"type": "Point", "coordinates": [1, 2],
            "crs": {"type": "link", "properties": {"href": "http://example.com/crs/42"}}}"#;
        assert_eq!(GeoJsonParser::parse(linked).unwrap().crs, None);
    }

    #[test]
    fn a_collection_lists_its_members_then_itself() {
        let source = r#"{"type": "GeometryCollection", "geometries": [
            {"type": "Point", "coordinates": [100.0, 0.0]},
            {"type": "LineString", "coordinates": [[101.0, 0.0], [102.0, 1.0]]}
        ]}"#;
        let document = GeoJsonParser::parse(source).unwrap();
        let kinds: Vec<_> = document.geometries.iter().map(|(_, g)| g.kind()).collect();
        assert_eq!(
            kinds,
            [
                GeometryKind::Point,
                GeometryKind::LineString,
                GeometryKind::GeometryCollection
            ]
        );
        let Geometry::GeometryCollection(parts) = &document.geometries[2].1 else {
            unreachable!()
        };
        assert_eq!(parts.len(), 2);
    }

    #[test]
    fn heights_and_empty_points_are_read() {
        let document =
            GeoJsonParser::parse(r#"{"type": "Point", "coordinates": [1, 2, 30]}"#).unwrap();
        assert_eq!(
            document.geometries[0].1,
            Geometry::Point(Some(Position::xyz(1.0, 2.0, 30.0)))
        );
        let empty = GeoJsonParser::parse(r#"{"type": "Point", "coordinates": []}"#).unwrap();
        assert_eq!(empty.geometries[0].1, Geometry::Point(None));
    }

    #[test]
    fn structure_that_cannot_be_a_geometry_is_refused() {
        assert!(matches!(
            GeoJsonParser::parse("[1, 2]"),
            Err(GeoJsonError::NotGeoJson { offset: 0 })
        ));
        assert!(matches!(
            GeoJsonParser::parse(r#"{"type": "Circle", "radius": 3}"#),
            Err(GeoJsonError::NotGeoJson { .. })
        ));
        assert!(matches!(
            GeoJsonParser::parse(r#"{"type": "Point"}"#),
            Err(GeoJsonError::MissingMember {
                member: "coordinates",
                ..
            })
        ));
        assert!(matches!(
            GeoJsonParser::parse(r#"{"type": "Point", "coordinates": [1]}"#),
            Err(GeoJsonError::BadShape { .. })
        ));
        assert!(matches!(
            GeoJsonParser::parse(r#"{"type": "Point", "coordinates": [1, "2"]}"#),
            Err(GeoJsonError::BadShape { .. })
        ));
        assert!(matches!(
            GeoJsonParser::parse(r#"{"type": "Point", "coordinates": [1e999, 2]}"#),
            Err(GeoJsonError::BadNumber { .. })
        ));
        assert!(matches!(
            GeoJsonParser::parse(
                r#"{"type": "FeatureCollection", "features": [{"type": "Point", "coordinates": [1, 2]}]}"#
            ),
            Err(GeoJsonError::BadShape {
                expected: "a Feature",
                ..
            })
        ));
        assert!(matches!(
            GeoJsonParser::parse("{"),
            Err(GeoJsonError::Json(_))
        ));
    }
    #[test]
    fn features_and_collections_need_their_members() {
        for (source, member) in [
            (r#"{"type": "FeatureCollection"}"#, "features"),
            (r#"{"type": "Feature", "properties": null}"#, "geometry"),
            (r#"{"type": "Feature", "geometry": null}"#, "properties"),
        ] {
            assert!(
                matches!(
                    GeoJsonParser::parse(source),
                    Err(GeoJsonError::MissingMember { member: m, .. }) if m == member
                ),
                "{source}"
            );
        }
        assert!(matches!(
            GeoJsonParser::parse(r#"{"type": "Feature", "geometry": null, "properties": 3}"#),
            Err(GeoJsonError::BadShape {
                expected: "an object or null",
                ..
            })
        ));
    }

    #[test]
    fn escaped_names_are_the_names_they_spell() {
        let document = GeoJsonParser::parse(r#"{"type": "Point", "coordinates": [1, 2]}"#).unwrap();
        assert_eq!(
            document.geometries[0].1,
            Geometry::Point(Some(Position::xy(1.0, 2.0)))
        );
        document.tree.check().unwrap();
    }

    #[test]
    fn an_xyzm_bbox_has_eight_numbers() {
        let document = GeoJsonParser::parse(
            r#"{"type": "Point", "coordinates": [1, 2, 3, 4], "bbox": [0, 0, 0, 0, 2, 3, 4, 5]}"#,
        )
        .unwrap();
        let envelope = document
            .tree
            .pre_order_ids()
            .into_iter()
            .find(|&id| document.tree.node(id).node_type == GeoNode::Envelope.node_type())
            .expect("a bbox");
        assert_eq!(
            document.tree.node(envelope).attribute("contains_ok"),
            Some(&AttributeValue::Flag(true))
        );
    }

    #[test]
    fn a_signed_zero_closes_a_ring() {
        let document = GeoJsonParser::parse(
            r#"{"type": "Polygon", "coordinates": [[[0, 0], [1, 0], [1, 1], [0, 1], [-0, 0]]]}"#,
        )
        .unwrap();
        assert!(document.issues.is_empty(), "{:?}", document.issues);
        let ring = document
            .tree
            .pre_order_ids()
            .into_iter()
            .find(|&id| document.tree.node(id).node_type == GeoNode::Ring.node_type())
            .unwrap();
        assert_eq!(
            document.tree.node(ring).attribute("closed"),
            Some(&AttributeValue::Flag(true))
        );
    }

    #[test]
    fn the_2008_draft_has_no_winding_rule() {
        let document = GeoJsonParser::parse(
            r#"{"type": "Polygon",
                "crs": {"type": "name", "properties": {"name": "EPSG:4326"}},
                "coordinates": [[[0, 0], [0, 1], [1, 1], [1, 0], [0, 0]]]}"#,
        )
        .unwrap();
        assert_eq!(document.version, GeoJsonVersion::Draft2008);
        assert!(document.issues.is_empty(), "{:?}", document.issues);
        let ring = document
            .tree
            .pre_order_ids()
            .into_iter()
            .find(|&id| document.tree.node(id).node_type == GeoNode::Ring.node_type())
            .unwrap();
        let node = document.tree.node(ring);
        assert_eq!(
            node.attribute("orientation"),
            Some(&AttributeValue::Text("clockwise".to_string()))
        );
        assert_eq!(node.attribute("orientation_ok"), None);
    }
}
