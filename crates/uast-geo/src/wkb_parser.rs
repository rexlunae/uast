//! The WKB entry points.

use crate::wkb_reader::Reader;
use crate::{Wkb, WkbError};
use serde::{Deserialize, Serialize};

/// A reader for well-known binary: OGC and ISO WKB, PostGIS's EWKB, and the
/// GeoPackage geometry blob that wraps WKB in a header.
///
/// Every geometry states its own byte order, so a reader takes it per geometry —
/// a collection may mix the two — through the shared `ByteOrder`. ISO writes the
/// dimension in the thousands of the type code (1003 is a `POLYGON Z`); EWKB in
/// flag bits that also announce an SRID. A text that uses the flags declares
/// `code:ewkb`.
///
/// Every node spans the bytes it was read from, and every double is a `Number`
/// leaf over its eight bytes with its value as the shortest decimal that reads
/// back as the same double, so the tree says which bytes hold which ordinate.
/// Each geometry node carries its `byte_order` and raw `wkb_type`; a ring its
/// `closed` and `orientation`; a GeoPackage envelope its `contains_ok`.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WkbParser;

impl WkbParser {
    /// Reads a WKB or EWKB geometry that is the whole of `bytes`.
    pub fn parse(bytes: &[u8]) -> Result<Wkb, WkbError> {
        Reader::new(bytes).read_wkb()
    }

    /// Reads a GeoPackage geometry blob (GeoPackage 1.0–1.4, §2.1.3).
    pub fn parse_geopackage(bytes: &[u8]) -> Result<Wkb, WkbError> {
        Reader::new(bytes).read_geopackage()
    }
}

#[cfg(test)]
mod tests {
    use super::WkbParser;
    use crate::{WkbError, WkbWriteError, WkbWriter, WktParser};
    use uast_core::{
        AttributeValue, ByteOrder, CrsId, GeoNode, Geometry, GeometryKind, NodeType, Position, Tree,
    };

    fn geometry(wkt: &str) -> Geometry {
        WktParser::parse(wkt).unwrap().geometry
    }

    fn language(tree: &Tree) -> &str {
        tree.node(tree.root())
            .attribute(uast_core::AttributeKey::Language)
            .and_then(AttributeValue::as_text)
            .unwrap()
    }

    #[test]
    fn the_ogc_example_reads_in_both_byte_orders() {
        // POINT (1 2), little-endian, as every WKB reference spells it.
        let little = [
            0x01, 0x01, 0x00, 0x00, 0x00, 0, 0, 0, 0, 0, 0, 0xF0, 0x3F, 0, 0, 0, 0, 0, 0, 0, 0x40,
        ];
        let read = WkbParser::parse(&little).unwrap();
        assert_eq!(read.geometry, Geometry::Point(Some(Position::xy(1.0, 2.0))));
        assert_eq!(language(&read.tree), "code:wkb");
        let big = WkbWriter::write(&read.geometry, ByteOrder::Big).unwrap();
        assert_eq!(big[0], 0);
        assert_eq!(WkbParser::parse(&big).unwrap().geometry, read.geometry);
    }

    #[test]
    fn every_kind_round_trips_through_the_writer() {
        for wkt in [
            "POINT (30 10)",
            "POINT ZM (1 2 3 4)",
            "POINT EMPTY",
            "LINESTRING M (30 10 1, 10 30 2)",
            "POLYGON ((35 10, 45 45, 15 40, 10 20, 35 10), (20 30, 35 35, 30 20, 20 30))",
            "MULTIPOINT (10 40, 40 30)",
            "MULTILINESTRING ((10 10, 20 20), (40 40, 30 30))",
            "MULTIPOLYGON (((30 20, 45 40, 10 40, 30 20)), ((15 5, 40 10, 10 20, 15 5)))",
            "GEOMETRYCOLLECTION (POINT (40 10), LINESTRING (10 10, 20 20))",
            "COMPOUNDCURVE (CIRCULARSTRING (0 0, 1 1, 1 0), (1 0, 0 1))",
            "CURVEPOLYGON (CIRCULARSTRING (0 0, 4 0, 4 4, 0 4, 0 0))",
            "MULTISURFACE (CURVEPOLYGON (CIRCULARSTRING (0 0, 4 0, 4 4, 0 4, 0 0)), ((10 10, 14 12, 11 10, 10 10)))",
            "POLYHEDRALSURFACE Z (((0 0 0, 0 1 0, 1 1 0, 0 0 0)))",
            "TIN (((0 0, 0 1, 1 0, 0 0)))",
        ] {
            let expected = geometry(wkt);
            for order in [ByteOrder::Little, ByteOrder::Big] {
                let bytes = WkbWriter::write(&expected, order).unwrap();
                let read = WkbParser::parse(&bytes).unwrap_or_else(|e| panic!("{wkt}: {e}"));
                assert_eq!(read.geometry, expected, "{wkt}");
                read.tree.check().unwrap();
                // The body spans every byte.
                let body = read.tree.body().unwrap();
                assert_eq!(read.tree.node(body).span.end as usize, bytes.len());
            }
        }
    }

    #[test]
    fn every_double_is_a_number_over_its_bytes() {
        let bytes =
            WkbWriter::write(&geometry("LINESTRING (0.1 2, 3 4.5)"), ByteOrder::Little).unwrap();
        let read = WkbParser::parse(&bytes).unwrap();
        let tree = &read.tree;
        let values: Vec<_> = tree
            .pre_order_ids()
            .into_iter()
            .filter(|id| tree.node(*id).node_type == NodeType::NUMBER)
            .map(|id| {
                let node = tree.node(id);
                assert_eq!(node.span.end - node.span.start, 8);
                node.attribute("value")
                    .and_then(AttributeValue::as_text)
                    .unwrap()
                    .to_string()
            })
            .collect();
        assert_eq!(values, ["0.1", "2", "3", "4.5"]);
        // Byte order byte, type word and count come first: 9 bytes.
        let first = tree
            .pre_order_ids()
            .into_iter()
            .find(|id| GeoNode::from_type(tree.node(*id).node_type) == Some(GeoNode::Position))
            .unwrap();
        assert_eq!(tree.node(first).span.start, 9);
    }

    #[test]
    fn ewkb_flags_and_srid_are_read() {
        // SRID=4326;POINT Z (1 2 3) as PostGIS writes it: type 0xA0000001.
        let mut bytes = vec![0x01];
        bytes.extend(0xA000_0001u32.to_le_bytes());
        bytes.extend(4326u32.to_le_bytes());
        for value in [1.0f64, 2.0, 3.0] {
            bytes.extend(value.to_le_bytes());
        }
        let read = WkbParser::parse(&bytes).unwrap();
        assert_eq!(
            read.geometry,
            Geometry::Point(Some(Position::xyz(1.0, 2.0, 3.0)))
        );
        assert_eq!(read.srid, Some(4326));
        assert_eq!(read.crs, Some(CrsId::epsg(4326)));
        assert_eq!(language(&read.tree), "code:ewkb");
        // One attribute for one fact: the CRS, not the SRID beside it.
        let body = read.tree.node(read.tree.body().unwrap());
        assert_eq!(
            body.attribute("crs"),
            Some(&AttributeValue::Text(CrsId::epsg(4326).to_string()))
        );
        assert_eq!(body.attribute("srid"), None);
    }

    #[test]
    fn mixed_collections_code_each_member() {
        let mixed = Geometry::GeometryCollection(vec![
            Geometry::Point(Some(Position::xyz(1.0, 2.0, 3.0))),
            Geometry::Point(Some(Position::xy(4.0, 5.0))),
            Geometry::Point(None),
        ]);
        let bytes = WkbWriter::write(&mixed, ByteOrder::Little).unwrap();
        assert_eq!(WkbParser::parse(&bytes).unwrap().geometry, mixed);
        assert_eq!(
            WkbWriter::write(
                &Geometry::LineString(vec![Position::xyz(0.0, 0.0, 1.0), Position::xy(1.0, 1.0)]),
                ByteOrder::Little
            ),
            Err(WkbWriteError::MixedDimensions)
        );
    }

    #[test]
    fn a_geopackage_blob_keeps_its_header_and_checks_its_envelope() {
        let polygon = geometry("POLYGON ((0 0, 2 0, 2 2, 0 0))");
        let blob = |envelope: [f64; 4]| {
            let mut bytes = b"GP".to_vec();
            bytes.push(0); // version 1
            bytes.push(0b0000_0011); // little-endian header, XY envelope
            bytes.extend(4326i32.to_le_bytes());
            for value in envelope {
                bytes.extend(value.to_le_bytes());
            }
            bytes.extend(WkbWriter::write(&polygon, ByteOrder::Little).unwrap());
            bytes
        };
        let read = WkbParser::parse_geopackage(&blob([0.0, 2.0, 0.0, 2.0])).unwrap();
        assert_eq!(read.geometry, polygon);
        // srs_id is a row of the file's table, not an EPSG code the blob asserts.
        assert_eq!(read.srid, Some(4326));
        assert_eq!(read.crs, None);
        assert_eq!(language(&read.tree), "code:geopackage");
        let envelope = read.envelope.unwrap();
        assert_eq!(envelope.max, Position::xy(2.0, 2.0));
        let tree = &read.tree;
        let node = tree
            .pre_order_ids()
            .into_iter()
            .find(|id| GeoNode::from_type(tree.node(*id).node_type) == Some(GeoNode::Envelope))
            .unwrap();
        assert_eq!(
            tree.node(node).attribute("contains_ok"),
            Some(&AttributeValue::Flag(true))
        );

        let wrong = WkbParser::parse_geopackage(&blob([0.0, 1.0, 0.0, 1.0])).unwrap();
        let tree = &wrong.tree;
        let node = tree
            .pre_order_ids()
            .into_iter()
            .find(|id| GeoNode::from_type(tree.node(*id).node_type) == Some(GeoNode::Envelope))
            .unwrap();
        assert_eq!(
            tree.node(node).attribute("contains_ok"),
            Some(&AttributeValue::Flag(false))
        );

        let body = read.tree.node(read.tree.body().unwrap());
        assert_eq!(
            body.attribute("empty_ok"),
            Some(&AttributeValue::Flag(true))
        );
        let mut lying = blob([0.0, 2.0, 0.0, 2.0]);
        lying[3] |= 0b1_0000; // claims an empty geometry
        let lying = WkbParser::parse_geopackage(&lying).unwrap();
        assert_eq!(lying.geometry, polygon);
        let body = lying.tree.node(lying.tree.body().unwrap());
        assert_eq!(
            body.attribute("empty_ok"),
            Some(&AttributeValue::Flag(false))
        );

        // Without a CRS, a minimum above its maximum does not wrap: it contains nothing.
        let inverted = WkbParser::parse_geopackage(&blob([10.0, 0.0, 0.0, 2.0])).unwrap();
        let tree = &inverted.tree;
        let node = tree
            .pre_order_ids()
            .into_iter()
            .find(|id| GeoNode::from_type(tree.node(*id).node_type) == Some(GeoNode::Envelope))
            .unwrap();
        assert_eq!(
            tree.node(node).attribute("contains_ok"),
            Some(&AttributeValue::Flag(false))
        );
        assert_eq!(
            WkbParser::parse_geopackage(b"XX\0\0"),
            Err(WkbError::BadHeader {
                offset: 0,
                expected: "the GeoPackage magic GP"
            })
        );
    }

    #[test]
    fn a_signed_zero_closes_a_ring() {
        let ring = vec![
            Position::xy(0.0, 0.0),
            Position::xy(1.0, 0.0),
            Position::xy(1.0, 1.0),
            Position::xy(-0.0, 0.0),
        ];
        let bytes = WkbWriter::write(&Geometry::Polygon(vec![ring]), ByteOrder::Little).unwrap();
        let tree = WkbParser::parse(&bytes).unwrap().tree;
        let closed: Vec<_> = tree
            .pre_order_ids()
            .into_iter()
            .filter_map(|id| tree.node(id).attribute("closed").cloned())
            .collect();
        assert_eq!(closed, vec![AttributeValue::Flag(true)]);
    }

    #[test]
    fn unwritable_geometries_are_refused() {
        let nan = Geometry::Point(Some(Position::xy(f64::NAN, f64::NAN)));
        assert_eq!(
            WkbWriter::write(&nan, ByteOrder::Little),
            Err(WkbWriteError::NanPoint)
        );
        let half = Geometry::Point(Some(Position::xy(f64::NAN, 1.0)));
        assert!(WkbWriter::write(&half, ByteOrder::Little).is_ok());

        let mut deep = Geometry::Point(Some(Position::xy(1.0, 2.0)));
        for _ in 0..64 {
            deep = Geometry::GeometryCollection(vec![deep]);
        }
        let bytes = WkbWriter::write(&deep, ByteOrder::Little).unwrap();
        assert_eq!(WkbParser::parse(&bytes).unwrap().geometry, deep);
        let deeper = Geometry::GeometryCollection(vec![deep]);
        assert_eq!(
            WkbWriter::write(&deeper, ByteOrder::Little),
            Err(WkbWriteError::DepthLimit { depth: 64 })
        );
    }

    #[test]
    fn a_collection_may_mix_byte_orders() {
        let mut bytes = vec![0x00];
        bytes.extend(4u32.to_be_bytes()); // MULTIPOINT, big-endian
        bytes.extend(2u32.to_be_bytes());
        bytes.extend(WkbWriter::write(&geometry("POINT (1 2)"), ByteOrder::Little).unwrap());
        bytes.extend(WkbWriter::write(&geometry("POINT (3 4)"), ByteOrder::Big).unwrap());
        let read = WkbParser::parse(&bytes).unwrap();
        assert_eq!(read.geometry, geometry("MULTIPOINT (1 2, 3 4)"));
        assert_eq!(read.geometry.kind(), GeometryKind::MultiPoint);
    }

    #[test]
    fn malformed_bytes_are_refused_where_they_go_wrong() {
        assert_eq!(
            WkbParser::parse(&[0x02]),
            Err(WkbError::BadByteOrder { offset: 0, byte: 2 })
        );
        let mut unknown = vec![0x01];
        unknown.extend(13u32.to_le_bytes());
        assert_eq!(
            WkbParser::parse(&unknown),
            Err(WkbError::BadType {
                offset: 1,
                code: 13
            })
        );
        // A line string that claims a billion points in a few bytes.
        let mut huge = vec![0x01];
        huge.extend(2u32.to_le_bytes());
        huge.extend(1_000_000_000u32.to_le_bytes());
        assert!(matches!(
            WkbParser::parse(&huge),
            Err(WkbError::Truncated { offset: 9, .. })
        ));
        let mut extra = WkbWriter::write(&geometry("POINT (1 2)"), ByteOrder::Little).unwrap();
        extra.push(0);
        assert_eq!(
            WkbParser::parse(&extra),
            Err(WkbError::TrailingBytes { offset: 21 })
        );
        // A multipolygon may not hold a point.
        let mut wrong = vec![0x01];
        wrong.extend(6u32.to_le_bytes());
        wrong.extend(1u32.to_le_bytes());
        wrong.extend(WkbWriter::write(&geometry("POINT (1 2)"), ByteOrder::Little).unwrap());
        assert!(matches!(
            WkbParser::parse(&wrong),
            Err(WkbError::BadMember { offset: 9, .. })
        ));
    }
}
