//! The WKT entry point.

use crate::wkt_reader::Reader;
use crate::{Wkt, WktError};
use serde::{Deserialize, Serialize};

/// A reader for well-known text: ISO 19125 / SQL/MM WKT, and PostGIS's EWKT.
///
/// Every geometry kind of the model is read, with `Z`, `M` and `ZM` keywords,
/// `EMPTY` geometries and members, both spellings of a multipoint, and the
/// untagged members of curve and surface collections. EWKT adds an `SRID=n;`
/// prefix and tags with the dimension glued on (`POINTM`); a text that uses
/// either declares `code:ewkt`, and any other `code:wkt`.
///
/// The tree is lossless: every keyword, parenthesis, comma, number and run of
/// whitespace is a token, so the text is the concatenation of the tokens. The
/// geometries are `geo` nodes; an untagged member is the node of its kind (a
/// multipolygon's members are `Polygon` nodes), a ring is a `Ring` with
/// `closed` and `orientation`, and a position a `Position` over its numbers.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WktParser;

impl WktParser {
    /// Reads one geometry.
    pub fn parse(source: &str) -> Result<Wkt, WktError> {
        Reader::new(source).read()
    }
}

#[cfg(test)]
mod tests {
    use super::WktParser;
    use crate::{WktError, WktWriter};
    use uast_core::{
        AttributeValue, CoordinateDimension, CrsId, GeoNode, Geometry, GeometryIssue, GeometryKind,
        NodeType, Position, Tree,
    };

    /// The text a tree's tokens and leaves spell, in order.
    fn rebuilt(source: &str, tree: &Tree) -> String {
        tree.pre_order_ids()
            .into_iter()
            .filter(|id| {
                let node = tree.node(*id);
                node.children.is_empty() && node.node_type != NodeType::ROOT
            })
            .map(|id| {
                let span = tree.node(id).span;
                &source[span.start as usize..span.end as usize]
            })
            .collect()
    }

    fn language(tree: &Tree) -> String {
        tree.node(tree.root())
            .attribute(uast_core::AttributeKey::Language)
            .and_then(AttributeValue::as_text)
            .unwrap()
            .to_string()
    }

    fn count(tree: &Tree, wanted: GeoNode) -> usize {
        tree.pre_order_ids()
            .into_iter()
            .filter(|id| GeoNode::from_type(tree.node(*id).node_type) == Some(wanted))
            .count()
    }

    #[test]
    fn every_kind_reads_and_writes_back_the_same_geometry() {
        for source in [
            "POINT (30 10)",
            "POINT Z (1 2 3)",
            "POINT M (1 2 3)",
            "POINT ZM (1 2 3 4)",
            "POINT EMPTY",
            "LINESTRING (30 10, 10 30, 40 40)",
            "POLYGON ((35 10, 45 45, 15 40, 10 20, 35 10), (20 30, 35 35, 30 20, 20 30))",
            "MULTIPOINT ((10 40), (40 30), (20 20), (30 10))",
            "MULTIPOINT (10 40, 40 30, 20 20, 30 10)",
            "MULTILINESTRING ((10 10, 20 20, 10 40), (40 40, 30 30, 40 20, 30 10))",
            "MULTIPOLYGON (((30 20, 45 40, 10 40, 30 20)), ((15 5, 40 10, 10 20, 5 10, 15 5)))",
            "GEOMETRYCOLLECTION (POINT (40 10), LINESTRING (10 10, 20 20, 10 40))",
            "CIRCULARSTRING (0 0, 1 1, 1 0)",
            "COMPOUNDCURVE (CIRCULARSTRING (0 0, 1 1, 1 0), (1 0, 0 1))",
            "CURVEPOLYGON (CIRCULARSTRING (0 0, 4 0, 4 4, 0 4, 0 0), (1 1, 3 3, 3 1, 1 1))",
            "MULTICURVE ((0 0, 5 5), CIRCULARSTRING (4 0, 4 4, 8 4))",
            "MULTISURFACE (CURVEPOLYGON (CIRCULARSTRING (0 0, 4 0, 4 4, 0 4, 0 0)), ((10 10, 14 12, 11 10, 10 10)))",
            "POLYHEDRALSURFACE Z (((0 0 0, 0 1 0, 1 1 0, 0 0 0)), ((0 0 0, 0 1 0, 0 1 1, 0 0 0)))",
            "TIN (((0 0, 0 1, 1 0, 0 0)), ((0 0, 1 0, 1 1, 0 0)))",
            "TRIANGLE ((0 0, 0 1, 1 0, 0 0))",
        ] {
            let read = WktParser::parse(source).unwrap_or_else(|e| panic!("{source}: {e}"));
            assert_eq!(rebuilt(source, &read.tree), source, "lossless");
            read.tree.check().unwrap();
            let written = WktWriter::write(&read.geometry).unwrap();
            let again = WktParser::parse(&written).unwrap_or_else(|e| panic!("{written}: {e}"));
            assert_eq!(again.geometry, read.geometry, "{source} -> {written}");
            assert_eq!(language(&read.tree), "code:wkt");
        }
    }

    #[test]
    fn the_tree_names_what_the_text_spells() {
        let source = "MULTIPOLYGON (((0 0, 4 0, 4 4, 0 0)), ((1 1, 2 1, 2 2, 1 1), (1.5 1.2, 1.6 1.3, 1.7 1.2, 1.5 1.2)))";
        let read = WktParser::parse(source).unwrap();
        let tree = &read.tree;
        let body = tree.body().unwrap();
        assert_eq!(
            GeoNode::from_type(tree.node(body).node_type),
            Some(GeoNode::Geometry(GeometryKind::MultiPolygon))
        );
        assert_eq!(count(tree, GeoNode::Geometry(GeometryKind::Polygon)), 2);
        assert_eq!(count(tree, GeoNode::Ring), 3);
        assert_eq!(count(tree, GeoNode::Position), 12);
        let Geometry::MultiPolygon(polygons) = &read.geometry else {
            unreachable!()
        };
        assert_eq!(polygons[1][1][0], Position::xy(1.5, 1.2));
    }

    #[test]
    fn case_and_whitespace_are_free_and_kept() {
        let source = "  polygon\n  z((0 0 1,1 0 1 , 1 1 1,0 0 1))\t";
        let read = WktParser::parse(source).unwrap();
        assert_eq!(rebuilt(source, &read.tree), source);
        assert_eq!(read.geometry.dimension(), Some(CoordinateDimension::Xyz));
    }

    #[test]
    fn ewkt_names_its_crs_and_glued_dimensions() {
        let source = "SRID=4326;POINT(-71.064544 42.28787)";
        let read = WktParser::parse(source).unwrap();
        assert_eq!(read.crs, Some(CrsId::epsg(4326)));
        assert_eq!(language(&read.tree), "code:ewkt");
        assert_eq!(rebuilt(source, &read.tree), source);
        let body = read.tree.body().unwrap();
        // One attribute for one fact: the CRS, not the SRID beside it.
        assert_eq!(
            read.tree.node(body).attribute("crs"),
            Some(&AttributeValue::Text(CrsId::epsg(4326).to_string()))
        );
        assert_eq!(read.tree.node(body).attribute("srid"), None);

        let measured = WktParser::parse("POINTM(0 0 5)").unwrap();
        assert_eq!(
            measured.geometry,
            Geometry::Point(Some(Position::xym(0.0, 0.0, 5.0)))
        );
        assert_eq!(language(&measured.tree), "code:ewkt");

        let unknown = WktParser::parse("SRID=0;POINT(1 2)").unwrap();
        assert_eq!(unknown.crs, None);
        let body = unknown.tree.body().unwrap();
        assert_eq!(
            unknown.tree.node(body).attribute("srid"),
            Some(&AttributeValue::Integer(0))
        );
    }

    #[test]
    fn members_cannot_contradict_their_collection() {
        for source in [
            "GEOMETRYCOLLECTION Z (POINT M (1 2 3))",
            "GEOMETRYCOLLECTION Z (POINTM(1 2 3))",
            "POINTM Z (1 2 3)",
        ] {
            assert!(
                matches!(
                    WktParser::parse(source),
                    Err(WktError::DimensionConflict { .. })
                ),
                "{source}"
            );
        }
        // Repeating the collection's keyword is fine, and so is a tagged member
        // that differs from what an untagged member's ordinates implied.
        WktParser::parse("GEOMETRYCOLLECTION Z (POINT Z (1 2 3))").unwrap();
        for source in [
            "MULTICURVE ((0 0, 1 1), LINESTRING Z (2 2 3, 3 3 4))",
            "MULTISURFACE (((0 0, 1 0, 1 1, 0 0)), POLYGON M ((0 0 1, 1 0 1, 1 1 1, 0 0 1)))",
        ] {
            let read = WktParser::parse(source).unwrap_or_else(|e| panic!("{source}: {e}"));
            let written = WktWriter::write(&read.geometry).unwrap();
            assert_eq!(WktParser::parse(&written).unwrap().geometry, read.geometry);
        }
    }

    #[test]
    fn a_signed_zero_closes_a_ring() {
        let read = WktParser::parse("POLYGON ((0 0, 1 0, 1 1, -0 0))").unwrap();
        assert!(read.issues.is_empty(), "{:?}", read.issues);
        let ring = read
            .tree
            .pre_order_ids()
            .into_iter()
            .find(|&id| read.tree.node(id).node_type == GeoNode::Ring.node_type())
            .unwrap();
        assert_eq!(
            read.tree.node(ring).attribute("closed"),
            Some(&AttributeValue::Flag(true))
        );
    }

    #[test]
    fn an_open_ring_is_read_and_reported() {
        let read = WktParser::parse("POLYGON ((0 0, 1 0, 1 1, 0 1))").unwrap();
        assert_eq!(
            read.issues,
            vec![GeometryIssue::RingNotClosed { path: vec![0] }]
        );
        let tree = &read.tree;
        let ring = tree
            .pre_order_ids()
            .into_iter()
            .find(|id| GeoNode::from_type(tree.node(*id).node_type) == Some(GeoNode::Ring))
            .unwrap();
        assert_eq!(
            tree.node(ring).attribute("closed"),
            Some(&AttributeValue::Flag(false))
        );
    }

    #[test]
    fn a_collection_member_inherits_the_declared_dimension() {
        let read = WktParser::parse("GEOMETRYCOLLECTION M (POINT (1 2 3))").unwrap();
        assert_eq!(read.geometry.dimension(), Some(CoordinateDimension::Xym));
    }

    #[test]
    fn malformed_text_is_refused_where_it_goes_wrong() {
        assert_eq!(
            WktParser::parse("POINT (1 2"),
            Err(WktError::UnexpectedEnd { expected: ")" })
        );
        assert_eq!(
            WktParser::parse("CIRCLE (1 2)"),
            Err(WktError::Unexpected {
                offset: 0,
                expected: "a geometry tag"
            })
        );
        assert_eq!(
            WktParser::parse("POINT Z (1 2)"),
            Err(WktError::DimensionMismatch {
                offset: 9,
                expected: 3,
                found: 2
            })
        );
        assert_eq!(
            WktParser::parse("LINESTRING (0 0, 1 1 1)"),
            Err(WktError::DimensionMismatch {
                offset: 17,
                expected: 2,
                found: 3
            })
        );
        assert_eq!(
            WktParser::parse("POINT (1 2) x"),
            Err(WktError::TrailingContent { offset: 12 })
        );
        assert!(matches!(
            WktParser::parse("POINT (1 2, 3 4)"),
            Err(WktError::Unexpected { .. })
        ));
        assert!(matches!(
            WktParser::parse("MULTIPOINT ((1 2, 3 4))"),
            Err(WktError::Unexpected { .. })
        ));
        assert!(matches!(
            WktParser::parse("COMPOUNDCURVE (POINT (1 2))"),
            Err(WktError::Unexpected { .. })
        ));
        let deep = format!(
            "{}POINT EMPTY{}",
            "GEOMETRYCOLLECTION (".repeat(70),
            ")".repeat(70)
        );
        assert_eq!(
            WktParser::parse(&deep),
            Err(WktError::DepthLimit { depth: 64 })
        );
    }
}
