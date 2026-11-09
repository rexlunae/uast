use crate::shp_reader::Reader;
use crate::{ShapefileError, Shp, Shx};
use serde::{Deserialize, Serialize};

/// A reader for the geometry files of an ESRI shapefile: the `.shp` main file
/// and its `.shx` index.
///
/// The tree follows the bytes, each integer and double a `Number` leaf over its
/// own bytes, and each record a `Feature` node holding its geometry node. What
/// the file claims is checked and kept beside the claim: the header's file
/// length (`length_ok`), each box against its shapes (`contains_ok`), each
/// record's number against its place (`number_ok`), its type against the
/// file's (`type_ok`), and its content length against what was read
/// (`length_ok`). A polygon's rings are sorted into polygons by the format's
/// rule — exteriors clockwise, holes counter-clockwise, a hole inside its
/// exterior — and a ring that breaks it is reported.
///
/// The `.dbf` attribute table is [`DbfParser`](crate::DbfParser)'s; the `.prj`
/// is WKT for a coordinate reference system.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShpParser;

impl ShpParser {
    /// Reads a `.shp` main file.
    pub fn parse_shp(bytes: &[u8]) -> Result<Shp, ShapefileError> {
        Reader::new(bytes).read_shp()
    }

    /// Reads a `.shx` index. Check it against its main file with
    /// [`Shx::check`](crate::Shx::check).
    pub fn parse_shx(bytes: &[u8]) -> Result<Shx, ShapefileError> {
        Reader::new(bytes).read_shx()
    }
}

#[cfg(test)]
mod tests {
    use super::ShpParser;
    use crate::{IndexMismatch, ShapeType, ShapefileError, ShxEntry};
    use uast_core::{
        AttributeValue, GeoNode, Geometry, GeometryIssue, GeometryKind, NodeId, Position,
        RingOrientation, Tree,
    };

    /// A shapefile writer for the tests: a header for a type and a box, then
    /// records from their contents, with the `.shx` that indexes them.
    struct Files {
        shape_type: i32,
        bounds: [f64; 8],
        records: Vec<Vec<u8>>,
    }

    impl Files {
        fn header(&self, length: usize) -> Vec<u8> {
            let mut bytes = Vec::new();
            bytes.extend(9994i32.to_be_bytes());
            bytes.extend([0u8; 20]);
            bytes.extend(((length / 2) as i32).to_be_bytes());
            bytes.extend(1000i32.to_le_bytes());
            bytes.extend(self.shape_type.to_le_bytes());
            for value in self.bounds {
                bytes.extend(value.to_le_bytes());
            }
            bytes
        }

        fn shp(&self) -> Vec<u8> {
            let length = 100 + self.records.iter().map(|r| 8 + r.len()).sum::<usize>();
            let mut bytes = self.header(length);
            for (index, content) in self.records.iter().enumerate() {
                bytes.extend((index as i32 + 1).to_be_bytes());
                bytes.extend(((content.len() / 2) as i32).to_be_bytes());
                bytes.extend(content);
            }
            bytes
        }

        fn shx(&self) -> Vec<u8> {
            let mut bytes = self.header(100 + 8 * self.records.len());
            let mut offset = 100;
            for content in &self.records {
                bytes.extend(((offset / 2) as i32).to_be_bytes());
                bytes.extend(((content.len() / 2) as i32).to_be_bytes());
                offset += 8 + content.len();
            }
            bytes
        }
    }

    fn doubles(values: &[f64]) -> Vec<u8> {
        values.iter().flat_map(|v| v.to_le_bytes()).collect()
    }

    fn ints(values: &[i32]) -> Vec<u8> {
        values.iter().flat_map(|v| v.to_le_bytes()).collect()
    }

    /// A polygon record's content from rings of (x, y).
    fn polygon(code: i32, rings: &[&[(f64, f64)]]) -> Vec<u8> {
        let points: Vec<(f64, f64)> = rings.iter().flat_map(|r| r.iter().copied()).collect();
        let xs = points.iter().map(|p| p.0);
        let ys = points.iter().map(|p| p.1);
        let bounds = [
            xs.clone().fold(f64::INFINITY, f64::min),
            ys.clone().fold(f64::INFINITY, f64::min),
            xs.fold(f64::NEG_INFINITY, f64::max),
            ys.fold(f64::NEG_INFINITY, f64::max),
        ];
        let mut starts = Vec::new();
        let mut at = 0;
        for ring in rings {
            starts.push(at);
            at += ring.len() as i32;
        }
        let mut bytes = ints(&[code]);
        bytes.extend(doubles(&bounds));
        bytes.extend(ints(&[rings.len() as i32, points.len() as i32]));
        bytes.extend(ints(&starts));
        for (x, y) in &points {
            bytes.extend(doubles(&[*x, *y]));
        }
        bytes
    }

    const CLOCKWISE: &[(f64, f64)] = &[(0.0, 0.0), (0.0, 4.0), (4.0, 4.0), (4.0, 0.0), (0.0, 0.0)];
    const HOLE: &[(f64, f64)] = &[(1.0, 1.0), (2.0, 1.0), (2.0, 2.0), (1.0, 2.0), (1.0, 1.0)];
    const FAR: &[(f64, f64)] = &[
        (10.0, 10.0),
        (10.0, 11.0),
        (11.0, 11.0),
        (11.0, 10.0),
        (10.0, 10.0),
    ];

    fn attribute<'t>(tree: &'t Tree, node: NodeId, key: &str) -> Option<&'t AttributeValue> {
        tree.node(node).attribute(key)
    }

    #[test]
    fn points_are_features_with_their_ordinates() {
        let files = Files {
            shape_type: 11,
            bounds: [1.0, 2.0, 1.0, 2.0, 3.0, 3.0, 4.0, 4.0],
            records: vec![{
                let mut content = ints(&[11]);
                content.extend(doubles(&[1.0, 2.0, 3.0, 4.0]));
                content
            }],
        };
        let shp = ShpParser::parse_shp(&files.shp()).expect("the file reads");
        shp.tree.check().expect("the tree is well formed");
        assert_eq!(shp.shape_type, ShapeType::PointZ);
        assert_eq!(shp.records.len(), 1);
        assert_eq!(
            shp.records[0].geometry,
            Some(Geometry::Point(Some(Position::xyzm(1.0, 2.0, 3.0, 4.0))))
        );
        let feature = shp.records[0].node;
        assert_eq!(
            shp.tree.node(feature).node_type,
            GeoNode::Feature.node_type()
        );
        for verdict in ["number_ok", "type_ok", "length_ok"] {
            assert_eq!(
                attribute(&shp.tree, feature, verdict),
                Some(&AttributeValue::Flag(true)),
                "{verdict}"
            );
        }
        assert_eq!(shp.issues, vec![]);
        let measures = shp.measure_range.expect("a Z type has a measure range");
        assert_eq!((measures.0.value(), measures.1.value()), (4.0, 4.0));
    }

    #[test]
    fn holes_find_their_exteriors() {
        let files = Files {
            shape_type: 5,
            bounds: [0.0, 0.0, 11.0, 11.0, 0.0, 0.0, 0.0, 0.0],
            records: vec![polygon(5, &[CLOCKWISE, FAR, HOLE])],
        };
        let shp = ShpParser::parse_shp(&files.shp()).expect("the file reads");
        let Some(Geometry::MultiPolygon(polygons)) = &shp.records[0].geometry else {
            panic!(
                "two exteriors make a multipolygon: {:?}",
                shp.records[0].geometry
            );
        };
        assert_eq!(polygons.len(), 2);
        assert_eq!(polygons[0].len(), 2, "the hole joins the square around it");
        assert_eq!(polygons[1].len(), 1);
        assert_eq!(shp.issues, vec![]);

        let header = shp.tree.node(shp.tree.body().unwrap()).children[0];
        let header_box = *shp.tree.node(header).children.last().unwrap();
        assert_eq!(
            attribute(&shp.tree, header_box, "contains_ok"),
            Some(&AttributeValue::Flag(true))
        );
        assert_eq!(
            attribute(&shp.tree, header, "length_ok"),
            Some(&AttributeValue::Flag(true))
        );
    }

    #[test]
    fn a_counter_clockwise_ring_alone_is_reported() {
        let reversed: Vec<(f64, f64)> = CLOCKWISE.iter().rev().copied().collect();
        let files = Files {
            shape_type: 5,
            bounds: [0.0, 0.0, 4.0, 4.0, 0.0, 0.0, 0.0, 0.0],
            records: vec![polygon(5, &[&reversed])],
        };
        let shp = ShpParser::parse_shp(&files.shp()).expect("the file reads");
        assert!(matches!(
            shp.records[0].geometry,
            Some(Geometry::Polygon(ref rings)) if rings.len() == 1
        ));
        assert_eq!(shp.issues.len(), 1);
        assert_eq!(
            shp.issues[0].issue,
            GeometryIssue::WrongOrientation {
                path: vec![0],
                expected: RingOrientation::Clockwise,
                found: RingOrientation::CounterClockwise,
            }
        );
    }

    #[test]
    fn a_box_that_misses_its_shapes_is_kept_and_judged() {
        let files = Files {
            shape_type: 5,
            bounds: [0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0],
            records: vec![polygon(5, &[CLOCKWISE])],
        };
        let shp = ShpParser::parse_shp(&files.shp()).expect("the file reads");
        let header = shp.tree.node(shp.tree.body().unwrap()).children[0];
        let header_box = *shp.tree.node(header).children.last().unwrap();
        assert_eq!(
            attribute(&shp.tree, header_box, "contains_ok"),
            Some(&AttributeValue::Flag(false))
        );
    }

    #[test]
    fn lines_and_null_shapes() {
        let mut line = ints(&[3]);
        line.extend(doubles(&[0.0, 0.0, 2.0, 2.0]));
        line.extend(ints(&[2, 4, 0, 2]));
        line.extend(doubles(&[0.0, 0.0, 1.0, 1.0, 1.0, 0.0, 2.0, 2.0]));
        let files = Files {
            shape_type: 3,
            bounds: [0.0, 0.0, 2.0, 2.0, 0.0, 0.0, 0.0, 0.0],
            records: vec![line, ints(&[0])],
        };
        let shp = ShpParser::parse_shp(&files.shp()).expect("the file reads");
        let Some(Geometry::MultiLineString(lines)) = &shp.records[0].geometry else {
            panic!("two parts are two lines");
        };
        assert_eq!(lines.len(), 2);
        assert_eq!(shp.records[1].geometry, None);
        let geometry = shp.tree.node(shp.records[0].node).children[3];
        assert_eq!(
            shp.tree.node(geometry).node_type,
            GeoNode::Geometry(GeometryKind::MultiLineString).node_type()
        );
    }

    #[test]
    fn a_polygon_z_reads_its_heights_and_optional_measures() {
        let mut content = polygon(15, &[CLOCKWISE]);
        content.extend(doubles(&[0.0, 9.0]));
        content.extend(doubles(&[1.0, 2.0, 3.0, 4.0, 1.0]));
        let files = Files {
            shape_type: 15,
            bounds: [0.0, 0.0, 4.0, 4.0, 0.0, 9.0, 0.0, 0.0],
            records: vec![content],
        };
        let shp = ShpParser::parse_shp(&files.shp()).expect("the file reads");
        let Some(Geometry::Polygon(rings)) = &shp.records[0].geometry else {
            panic!("one ring is a polygon");
        };
        assert_eq!(rings[0][1], Position::xyz(0.0, 4.0, 2.0));
    }

    #[test]
    fn the_index_agrees_or_says_where_not() {
        let files = Files {
            shape_type: 5,
            bounds: [0.0, 0.0, 11.0, 11.0, 0.0, 0.0, 0.0, 0.0],
            records: vec![polygon(5, &[CLOCKWISE]), polygon(5, &[FAR])],
        };
        let shp = ShpParser::parse_shp(&files.shp()).unwrap();
        let shx = ShpParser::parse_shx(&files.shx()).unwrap();
        assert_eq!(shx.entries.len(), 2);
        assert_eq!(shx.entries[0].offset, 50);
        assert_eq!(shx.check(&shp), vec![]);

        let mut broken = shx.clone();
        broken.entries[1].offset += 1;
        assert!(matches!(
            broken.check(&shp)[..],
            [IndexMismatch::Entry {
                record: 1,
                index: ShxEntry { .. },
                ..
            }]
        ));
    }

    #[test]
    fn broken_structure_is_refused() {
        assert!(matches!(
            ShpParser::parse_shp(&[0; 10]),
            Err(ShapefileError::Truncated { .. })
        ));
        let mut wrong_code = Files {
            shape_type: 5,
            bounds: [0.0; 8],
            records: vec![],
        }
        .shp();
        wrong_code[3] = 0;
        assert!(matches!(
            ShpParser::parse_shp(&wrong_code),
            Err(ShapefileError::BadHeader { offset: 0, .. })
        ));
        let mut bad_parts = polygon(5, &[CLOCKWISE]);
        // The first part index is not 0.
        bad_parts[44..48].copy_from_slice(&3i32.to_le_bytes());
        let files = Files {
            shape_type: 5,
            bounds: [0.0, 0.0, 4.0, 4.0, 0.0, 0.0, 0.0, 0.0],
            records: vec![bad_parts],
        };
        assert!(matches!(
            ShpParser::parse_shp(&files.shp()),
            Err(ShapefileError::BadRecord { .. })
        ));
        // A count larger than the record is refused before it is allocated.
        let mut huge = polygon(5, &[CLOCKWISE]);
        huge[40..44].copy_from_slice(&i32::MAX.to_le_bytes());
        let files = Files {
            shape_type: 5,
            bounds: [0.0; 8],
            records: vec![huge],
        };
        assert!(matches!(
            ShpParser::parse_shp(&files.shp()),
            Err(ShapefileError::Truncated { .. })
        ));
    }

    #[test]
    fn a_multipatch_unrolls_its_strips() {
        let mut content = ints(&[31]);
        content.extend(doubles(&[0.0, 0.0, 1.0, 1.0]));
        content.extend(ints(&[1, 4, 0, 0]));
        content.extend(doubles(&[0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 1.0]));
        content.extend(doubles(&[0.0, 0.0, 0.0, 0.0, 0.0, 0.0]));
        let files = Files {
            shape_type: 31,
            bounds: [0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0],
            records: vec![content],
        };
        let shp = ShpParser::parse_shp(&files.shp()).expect("the file reads");
        let Some(Geometry::PolyhedralSurface(polygons)) = &shp.records[0].geometry else {
            panic!("a multipatch is a surface");
        };
        assert_eq!(
            polygons.len(),
            2,
            "four positions in a strip are two triangles"
        );
        // A (0 0), B (1 0), C (0 1), D (1 1): ABC, then BCD turned over to
        // CBD, so both faces wind the same way.
        let (a, b, c, d) = (
            Position::xyz(0.0, 0.0, 0.0),
            Position::xyz(1.0, 0.0, 0.0),
            Position::xyz(0.0, 1.0, 0.0),
            Position::xyz(1.0, 1.0, 0.0),
        );
        assert_eq!(polygons[0], vec![vec![a, b, c, a]]);
        assert_eq!(polygons[1], vec![vec![c, b, d, c]]);
        assert_eq!(
            RingOrientation::of(&polygons[0][0]),
            RingOrientation::of(&polygons[1][0])
        );
    }

    #[test]
    fn a_height_range_is_checked_against_its_heights() {
        let mut content = polygon(15, &[CLOCKWISE]);
        content.extend(doubles(&[0.0, 0.0]));
        content.extend(doubles(&[0.0, 0.0, 9.0, 0.0, 0.0]));
        let files = Files {
            shape_type: 15,
            bounds: [0.0, 0.0, 4.0, 4.0, 0.0, 9.0, 0.0, 0.0],
            records: vec![content],
        };
        let shp = ShpParser::parse_shp(&files.shp()).expect("the file reads");
        let tree = &shp.tree;
        let z = tree
            .pre_order_ids()
            .into_iter()
            .find(|&id| attribute(tree, id, "role") == Some(&AttributeValue::Text("z".to_string())))
            .expect("a z group");
        assert_eq!(
            attribute(tree, z, "contains_ok"),
            Some(&AttributeValue::Flag(false))
        );
    }

    #[test]
    fn a_plain_point_takes_no_measure_from_extra_bytes() {
        let files = Files {
            shape_type: 1,
            bounds: [1.0, 2.0, 1.0, 2.0, 0.0, 0.0, 0.0, 0.0],
            records: vec![{
                let mut content = ints(&[1]);
                content.extend(doubles(&[1.0, 2.0, 3.0]));
                content
            }],
        };
        let shp = ShpParser::parse_shp(&files.shp()).expect("the file reads");
        assert_eq!(
            shp.records[0].geometry,
            Some(Geometry::Point(Some(Position::xy(1.0, 2.0))))
        );
        assert_eq!(
            attribute(&shp.tree, shp.records[0].node, "length_ok"),
            Some(&AttributeValue::Flag(false))
        );
    }
}
