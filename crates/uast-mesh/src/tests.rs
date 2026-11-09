//! Behaviour of the mesh readers.

use uast_core::{AttributeValue, ByteOrder, FileFormat, MeshNode, NodeId, NodeType, Tree};

use crate::{MeshDocument, MeshError, MeshFormat, MeshLimits, MeshParser};

/// Checks that the tokens, in pre-order, cover the file from its first byte
/// to its last with no gap and no overlap: lossless by token for text, by
/// byte span for binary.
fn assert_covers(bytes: &[u8], tree: &Tree) {
    tree.check().unwrap();
    let mut at = 0u64;
    for id in tree.pre_order_ids() {
        let node = tree.node(id);
        if node.node_type == NodeType::TOKEN {
            assert_eq!(
                node.span.start, at,
                "a gap or overlap before {:?}",
                node.span
            );
            at = node.span.end;
        }
    }
    assert_eq!(at, bytes.len() as u64, "the tokens stop short of the end");
}

fn kinds(tree: &Tree, kind: MeshNode) -> Vec<NodeId> {
    tree.pre_order_ids()
        .into_iter()
        .filter(|&id| MeshNode::from_type(tree.node(id).node_type) == Some(kind))
        .collect()
}

fn text<'a>(tree: &'a Tree, id: NodeId, key: &str) -> Option<&'a str> {
    tree.node(id)
        .attribute(key)
        .and_then(AttributeValue::as_text)
}

fn read(bytes: &[u8]) -> MeshDocument {
    let document = MeshParser::default().read(bytes).unwrap();
    assert_covers(bytes, &document.tree);
    document
}

fn language(tree: &Tree) -> &str {
    text(tree, tree.root(), "language").unwrap()
}

const ASCII_STL: &str = "solid wedge\n\
  facet normal 0 0 -1\n\
    outer loop\n\
      vertex 0 0 0\n\
      vertex 1 0 0\n\
      vertex 0 1 0\n\
    endloop\n\
  endfacet\r\n\
  facet normal 0 -1 0\n\
    outer loop\n\
      vertex 0 0 0\n\
      vertex 1.5e0 0 0\n\
      vertex 0 0 -2.25\n\
    endloop\n\
  endfacet\n\
endsolid wedge";

#[test]
fn an_ascii_stl_is_a_solid_of_facets() {
    let document = read(ASCII_STL.as_bytes());
    let tree = &document.tree;
    assert_eq!(document.format, MeshFormat::Stl);
    assert_eq!(language(tree), "code:stl");
    let groups = kinds(tree, MeshNode::Group);
    assert_eq!(groups.len(), 1);
    assert_eq!(text(tree, groups[0], "name"), Some("wedge"));
    assert_eq!(kinds(tree, MeshNode::Face).len(), 2);
    assert_eq!(kinds(tree, MeshNode::Normal).len(), 2);
    assert_eq!(kinds(tree, MeshNode::Vertex).len(), 6);
    assert_eq!(document.faces, vec![vec![0, 1, 2], vec![3, 4, 5]]);
    assert_eq!(document.vertices[4], [1.5, 0.0, 0.0]);
    assert_eq!(document.vertices[5], [0.0, 0.0, -2.25]);
    let mesh = kinds(tree, MeshNode::Mesh)[0];
    assert_eq!(
        tree.node(mesh).attribute("unit"),
        None,
        "STL states no unit"
    );
    assert_eq!(tree.byte_order_of(mesh).unwrap(), None);
}

#[test]
fn an_ascii_stl_that_stops_early_is_refused() {
    let cut = &ASCII_STL[..ASCII_STL.find("endsolid").unwrap()];
    assert_eq!(
        MeshParser::default().read(cut.as_bytes()),
        Err(MeshError::UnexpectedEnd {
            expected: "`endsolid`"
        })
    );
    let bad = ASCII_STL.replace("vertex 1 0 0", "vertex 1 zero 0");
    assert!(matches!(
        MeshParser::default().read(bad.as_bytes()),
        Err(MeshError::Number { .. })
    ));
}

/// A binary STL whose header opens with `solid`, as many writers' do.
fn binary_stl(facets: &[[[f32; 3]; 4]], trailing: &[u8]) -> Vec<u8> {
    let mut bytes = b"solid exported by a CAD tool".to_vec();
    bytes.resize(80, b' ');
    bytes.extend_from_slice(&(facets.len() as u32).to_le_bytes());
    for facet in facets {
        for point in facet {
            for coordinate in point {
                bytes.extend_from_slice(&coordinate.to_le_bytes());
            }
        }
        bytes.extend_from_slice(&7u16.to_le_bytes());
    }
    bytes.extend_from_slice(trailing);
    bytes
}

const FACETS: [[[f32; 3]; 4]; 2] = [
    [
        [0.0, 0.0, -1.0],
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
    ],
    [
        [0.0, -1.0, 0.0],
        [0.0, 0.0, 0.0],
        [1.5, 0.0, 0.0],
        [0.0, 0.0, -2.25],
    ],
];

#[test]
fn a_binary_stl_is_told_from_text_by_its_length() {
    let bytes = binary_stl(&FACETS, &[]);
    assert_eq!(MeshFormat::detect(&bytes), Some(MeshFormat::Stl));
    let document = read(&bytes);
    let tree = &document.tree;
    let mesh = kinds(tree, MeshNode::Mesh)[0];
    assert_eq!(tree.byte_order_of(mesh).unwrap(), Some(ByteOrder::Little));
    assert_eq!(
        tree.node(mesh).attribute("length_matches"),
        Some(&AttributeValue::Flag(true))
    );
    assert_eq!(kinds(tree, MeshNode::Header).len(), 1);
    assert_eq!(kinds(tree, MeshNode::Face).len(), 2);
    // The same geometry as the text file.
    let text_document = read(ASCII_STL.as_bytes());
    assert_eq!(document.vertices, text_document.vertices);
    assert_eq!(document.faces, text_document.faces);
    // A number's bytes are not its text, so its token carries its value.
    let vertex = kinds(tree, MeshNode::Vertex)[4];
    let first = tree.node(vertex).children[0];
    assert_eq!(text(tree, first, "value"), Some("1.5"));
    let face = kinds(tree, MeshNode::Face)[0];
    let attribute = *tree.node(face).children.last().unwrap();
    assert_eq!(text(tree, attribute, "role"), Some("attribute"));
    assert_eq!(text(tree, attribute, "value"), Some("7"));
}

#[test]
fn bytes_past_the_declared_facets_are_kept_and_a_short_file_is_refused() {
    let bytes = binary_stl(&FACETS, b"\0\0junk");
    let document = MeshParser::default()
        .read_as(MeshFormat::Stl, &bytes)
        .unwrap();
    assert_covers(&bytes, &document.tree);
    let tree = &document.tree;
    let mesh = kinds(tree, MeshNode::Mesh)[0];
    assert_eq!(
        tree.node(mesh).attribute("length_matches"),
        Some(&AttributeValue::Flag(false))
    );
    let last = *tree.node(mesh).children.last().unwrap();
    assert_eq!(text(tree, last, "role"), Some("trailing"));

    let full = binary_stl(&FACETS, &[]);
    let short = &full[..full.len() - 10];
    assert_eq!(
        MeshParser::default().read_as(MeshFormat::Stl, short),
        Err(MeshError::Truncated {
            expected: 184,
            actual: 174
        })
    );
}

#[test]
fn a_declared_count_past_the_limit_is_refused_before_reading() {
    let mut bytes = binary_stl(&[], &[]);
    bytes[80..84].copy_from_slice(&u32::MAX.to_le_bytes());
    bytes.resize(84 + 50 * 4, 0);
    let parser = MeshParser::with_limits(MeshLimits { max_items: 3 });
    assert!(matches!(
        parser.read_as(MeshFormat::Stl, &bytes),
        Err(MeshError::Truncated { .. })
    ));
    bytes[80..84].copy_from_slice(&4u32.to_le_bytes());
    assert_eq!(
        parser.read_as(MeshFormat::Stl, &bytes),
        Err(MeshError::TooLarge {
            declared: 4,
            limit: 3
        })
    );
}

const OBJ: &str = "# a textured square\n\
mtllib square.mtl\n\
o square\n\
v 0 0 0\n\
v 1 0 0\n\
v 1 1 0 \\\n  1.0\n\
v 0 1 0\n\
vt 0 0\n\
vn 0 0 1\n\
g front\n\
usemtl paint\n\
s off\n\
f 1/1/1 2/1/1 3/1/1\n\
f -4//1 -2//1 -1//1 # from the end\n\
\n\
l 1 2\n";

#[test]
fn an_obj_file_keeps_its_statements_and_groups() {
    let document = read(OBJ.as_bytes());
    let tree = &document.tree;
    assert_eq!(document.format, MeshFormat::Obj);
    assert_eq!(MeshFormat::detect(OBJ.as_bytes()), Some(MeshFormat::Obj));
    assert_eq!(language(tree), "code:obj");
    assert_eq!(document.vertices.len(), 4);
    assert_eq!(document.vertices[2], [1.0, 1.0, 0.0]);
    assert_eq!(document.faces, vec![vec![0, 1, 2], vec![0, 2, 3]]);
    assert_eq!(kinds(tree, MeshNode::Normal).len(), 1);
    assert_eq!(kinds(tree, MeshNode::TextureCoordinate).len(), 1);
    let groups = kinds(tree, MeshNode::Group);
    assert_eq!(
        groups
            .iter()
            .map(|&id| (text(tree, id, "keyword"), text(tree, id, "name")))
            .collect::<Vec<_>>(),
        vec![(Some("o"), Some("square")), (Some("g"), Some("front"))]
    );
    // Faces belong to the group that precedes them.
    let front = groups[1];
    let faces = kinds(tree, MeshNode::Face);
    assert!(
        faces
            .iter()
            .all(|&face| tree.parent_of(face) == Some(front))
    );
    let statements: Vec<_> = kinds(tree, MeshNode::Statement)
        .into_iter()
        .map(|id| text(tree, id, "keyword").unwrap())
        .collect();
    assert_eq!(statements, ["mtllib", "usemtl", "s", "l"]);
    // A corner's parts are numbers with their roles, between `/` symbols.
    let corner_roles: Vec<_> = tree
        .node(faces[0])
        .children
        .iter()
        .filter_map(|&id| text(tree, id, "role"))
        .take(3)
        .collect();
    assert_eq!(corner_roles, ["vertex", "texture", "normal"]);
}

#[test]
fn an_obj_face_must_name_a_vertex_the_file_has() {
    for (face, index) in [("f 1 2 5", 5), ("f 1 2 0", 0), ("f 1 2 -5", -5)] {
        let source = format!("v 0 0 0\nv 1 0 0\nv 0 1 0\nv 1 1 0\n{face}\n");
        assert!(
            matches!(
                MeshParser::default().read(source.as_bytes()),
                Err(MeshError::IndexOutOfRange { index: found, .. }) if found == index
            ),
            "{face}"
        );
    }
    assert!(matches!(
        MeshParser::default().read(b"v 0 0 0\nf 1 1/x 1\n"),
        Err(MeshError::Number { .. })
    ));
}

const PLY_HEADER: &str = "ply\n\
format FORMAT 1.0\n\
comment made for a test\n\
element vertex 4\n\
property float x\n\
property float y\n\
property float z\n\
property uchar red\n\
element face 2\n\
property list uchar int vertex_indices\n\
element edge 1\n\
property int vertex1\n\
property int vertex2\n\
end_header\n";

fn ply_header(format: &str) -> String {
    PLY_HEADER.replace("FORMAT", format)
}

const SQUARE: [[f32; 3]; 4] = [
    [0.0, 0.0, 0.0],
    [1.0, 0.0, 0.0],
    [1.0, 1.0, 0.5],
    [0.0, 1.0, 0.0],
];

fn binary_ply(order: ByteOrder) -> Vec<u8> {
    let name = match order {
        ByteOrder::Little => "binary_little_endian",
        ByteOrder::Big => "binary_big_endian",
    };
    let mut bytes = ply_header(name).into_bytes();
    let f32_bytes = |value: f32| match order {
        ByteOrder::Little => value.to_le_bytes(),
        ByteOrder::Big => value.to_be_bytes(),
    };
    let i32_bytes = |value: i32| match order {
        ByteOrder::Little => value.to_le_bytes(),
        ByteOrder::Big => value.to_be_bytes(),
    };
    for point in SQUARE {
        for coordinate in point {
            bytes.extend_from_slice(&f32_bytes(coordinate));
        }
        bytes.push(200);
    }
    for face in [[0, 1, 2], [0, 2, 3]] {
        bytes.push(3);
        for index in face {
            bytes.extend_from_slice(&i32_bytes(index));
        }
    }
    bytes.extend_from_slice(&i32_bytes(0));
    bytes.extend_from_slice(&i32_bytes(2));
    bytes
}

#[test]
fn an_ascii_ply_reads_its_header_and_its_elements() {
    let source = ply_header("ascii")
        + "0 0 0 200\n1 0 0 200\n1 1 0.5 200\n0 1 0 200\n3 0 1 2\n3 0 2 3\n0 2\n";
    let document = read(source.as_bytes());
    let tree = &document.tree;
    assert_eq!(document.format, MeshFormat::Ply);
    assert_eq!(language(tree), "code:ply");
    assert_eq!(document.vertices[2], [1.0, 1.0, 0.5]);
    assert_eq!(document.faces, vec![vec![0, 1, 2], vec![0, 2, 3]]);
    let elements = kinds(tree, MeshNode::Element);
    assert_eq!(
        elements
            .iter()
            .map(|&id| text(tree, id, "name").unwrap())
            .collect::<Vec<_>>(),
        ["vertex", "face", "edge"]
    );
    assert_eq!(kinds(tree, MeshNode::Property).len(), 7);
    let data: Vec<_> = kinds(tree, MeshNode::Data)
        .into_iter()
        .map(|id| text(tree, id, "element").unwrap())
        .collect();
    assert_eq!(data, ["vertex", "face", "edge"]);
    assert_eq!(kinds(tree, MeshNode::Record).len(), 1);
    let comment = kinds(tree, MeshNode::Statement)[1];
    assert_eq!(text(tree, comment, "keyword"), Some("comment"));
    let last = *tree.node(comment).children.last().unwrap();
    assert_eq!(text(tree, last, "kind"), Some("comment"));
    let span = tree.node(last).span;
    assert_eq!(
        &source[span.start as usize..span.end as usize],
        "made for a test"
    );
}

#[test]
fn a_binary_ply_reads_the_same_in_either_byte_order() {
    let ascii = read(
        (ply_header("ascii")
            + "0 0 0 200\n1 0 0 200\n1 1 0.5 200\n0 1 0 200\n3 0 1 2\n3 0 2 3\n0 2\n")
            .as_bytes(),
    );
    for order in [ByteOrder::Little, ByteOrder::Big] {
        let bytes = binary_ply(order);
        let document = read(&bytes);
        let tree = &document.tree;
        let mesh = kinds(tree, MeshNode::Mesh)[0];
        assert_eq!(tree.byte_order_of(mesh).unwrap(), Some(order));
        assert_eq!(document.vertices, ascii.vertices, "{order:?}");
        assert_eq!(document.faces, ascii.faces, "{order:?}");
        let vertex = kinds(tree, MeshNode::Vertex)[2];
        let values: Vec<_> = tree
            .node(vertex)
            .children
            .iter()
            .map(|&id| {
                (
                    text(tree, id, "property").unwrap(),
                    text(tree, id, "value").unwrap(),
                )
            })
            .collect();
        assert_eq!(
            values,
            [("x", "1"), ("y", "1"), ("z", "0.5"), ("red", "200")]
        );
    }
}

#[test]
fn a_ply_face_must_name_a_vertex_and_the_data_must_be_all_there() {
    let source = ply_header("ascii")
        + "0 0 0 200\n1 0 0 200\n1 1 0.5 200\n0 1 0 200\n3 0 1 9\n3 0 2 3\n0 2\n";
    assert!(matches!(
        MeshParser::default().read(source.as_bytes()),
        Err(MeshError::IndexOutOfRange { index: 9, .. })
    ));
    let short = ply_header("ascii") + "0 0 0 200\n";
    assert!(matches!(
        MeshParser::default().read(short.as_bytes()),
        Err(MeshError::UnexpectedEnd { .. })
    ));
    let bytes = binary_ply(ByteOrder::Little);
    assert!(matches!(
        MeshParser::default().read(&bytes[..bytes.len() - 1]),
        Err(MeshError::Truncated { .. })
    ));
    let bare = "ply\nformat ascii 1.0\nelement thing 2\nend_header\n\n\n";
    assert!(matches!(
        MeshParser::default().read(bare.as_bytes()),
        Err(MeshError::Syntax { .. })
    ));
    let extra = ply_header("ascii")
        + "0 0 0 200\n1 0 0 200\n1 1 0.5 200\n0 1 0 200\n3 0 1 2\n3 0 2 3\n0 2\n9\n";
    assert!(matches!(
        MeshParser::default().read(extra.as_bytes()),
        Err(MeshError::Syntax { .. })
    ));
}

const OFF: &str = "# a square\n\
COFF\n\
4 2 0\n\
0 0 0 255 0 0 255\n\
1 0 0 255 0 0 255\n\
1 1 0.5 255 0 0 255\n\
0 1 0 255 0 0 255\n\
\n\
3 0 1 2 0.5 0.5 0.5\n\
3 0 2 3\n";

#[test]
fn an_off_file_counts_then_lists() {
    let document = read(OFF.as_bytes());
    let tree = &document.tree;
    assert_eq!(document.format, MeshFormat::Off);
    assert_eq!(language(tree), "code:off");
    let header = kinds(tree, MeshNode::Header)[0];
    assert_eq!(text(tree, header, "keyword"), Some("COFF"));
    assert_eq!(document.vertices[2], [1.0, 1.0, 0.5]);
    assert_eq!(document.faces, vec![vec![0, 1, 2], vec![0, 2, 3]]);
    let face = kinds(tree, MeshNode::Face)[0];
    let roles: Vec<_> = tree
        .node(face)
        .children
        .iter()
        .filter_map(|&id| text(tree, id, "role"))
        .collect();
    assert_eq!(
        roles,
        [
            "count", "vertex", "vertex", "vertex", "colour", "colour", "colour"
        ]
    );
    // The counts may share the keyword's line.
    let inline = read(b"OFF 3 1 0\n0 0 0\n1 0 0\n0 1 0\n3 0 1 2\n");
    assert_eq!(inline.faces, vec![vec![0, 1, 2]]);
}

#[test]
fn an_off_file_is_checked_against_its_counts() {
    assert!(matches!(
        MeshParser::default().read(b"OFF\n3 1 0\n0 0 0\n1 0 0\n0 1 0\n3 0 1 3\n"),
        Err(MeshError::IndexOutOfRange { index: 3, .. })
    ));
    assert!(matches!(
        MeshParser::default().read(b"OFF\n3 1 0\n0 0 0\n1 0 0\n"),
        Err(MeshError::UnexpectedEnd { .. })
    ));
    assert!(matches!(
        MeshParser::default().read(b"OFF BINARY\n"),
        Err(MeshError::Unsupported { .. })
    ));
    assert!(matches!(
        MeshParser::default().read(b"OFF\n3 1 0\n0 0 0\n1 0 0\n0 1 0\n3 0 1 2\n4\n"),
        Err(MeshError::Syntax { .. })
    ));
}

#[test]
fn an_off_face_declaring_the_largest_count_is_refused() {
    assert!(matches!(
        MeshParser::default().read(b"OFF\n0 1 0\n18446744073709551615\n"),
        Err(MeshError::Syntax { .. })
    ));
}

#[test]
fn an_stl_facet_is_one_loop_of_three_vertices() {
    let quad = "solid a\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\n\
                vertex 0 1 0\nvertex 0 0 1\nendloop\nendfacet\nendsolid a\n";
    let no_loop = "solid a\nfacet normal 0 0 1\nvertex 0 0 0\nvertex 1 0 0\n\
                   vertex 0 1 0\nendfacet\nendsolid a\n";
    let open_loop = "solid a\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\n\
                     vertex 1 0 0\nvertex 0 1 0\nendfacet\nendsolid a\n";
    for source in [quad, no_loop, open_loop] {
        assert!(
            matches!(
                MeshParser::default().read_as(MeshFormat::Stl, source.as_bytes()),
                Err(MeshError::Syntax { .. })
            ),
            "{source}"
        );
    }
}

/// A one-triangle ASCII PLY whose face has the properties `face` declares
/// and the values `values`.
fn ply_face(face: &str, values: &str) -> String {
    format!(
        "ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\n\
         property float z\nelement face 1\n{face}end_header\n0 0 0\n1 0 0\n0 1 0\n{values}\n"
    )
}

#[test]
fn a_ply_face_takes_its_corners_from_vertex_indices_by_name() {
    let source = ply_face(
        "property list uchar float texcoord\nproperty list uchar int vertex_indices\n",
        "6 0 0 1 0 1 1 3 0 1 2",
    );
    let document = read(source.as_bytes());
    assert_eq!(document.faces, [vec![0, 1, 2]]);
    // A face whose only list has another name still has corners.
    let source = ply_face("property list uchar int corners\n", "3 2 1 0");
    assert_eq!(read(source.as_bytes()).faces, [vec![2, 1, 0]]);
}

#[test]
fn ply_values_must_fit_their_declared_types() {
    let fractional = ply_face("property list uchar float vertex_indices\n", "3 0 1.5 2");
    let wide = ply_face(
        "property uchar red\nproperty list uchar int vertex_indices\n",
        "256 3 0 1 2",
    );
    let negative = ply_face("property list uchar uint vertex_indices\n", "3 0 -1 2");
    for source in [fractional, wide, negative] {
        assert!(
            matches!(
                MeshParser::default().read(source.as_bytes()),
                Err(MeshError::Number { .. })
            ),
            "{source}"
        );
    }
}

#[test]
fn formats_are_detected_from_content_and_named_from_file_formats() {
    assert_eq!(MeshFormat::detect(OFF.as_bytes()), Some(MeshFormat::Off));
    assert_eq!(
        MeshFormat::detect(b"ply\r\nformat ascii 1.0\r\n"),
        Some(MeshFormat::Ply)
    );
    assert_eq!(
        MeshFormat::detect(ASCII_STL.as_bytes()),
        Some(MeshFormat::Stl)
    );
    assert_eq!(MeshFormat::detect(b"<svg/>"), None);
    assert_eq!(
        MeshParser::default().read(b"hello"),
        Err(MeshError::Unrecognized)
    );
    for (file_format, format) in [
        (FileFormat::Stl, MeshFormat::Stl),
        (FileFormat::Obj, MeshFormat::Obj),
        (FileFormat::Ply, MeshFormat::Ply),
        (FileFormat::Off, MeshFormat::Off),
    ] {
        assert_eq!(MeshFormat::of_file_format(file_format), Some(format));
        assert_eq!(
            format.language().to_string(),
            format!("code:{}", format.name())
        );
    }
    assert_eq!(
        MeshFormat::of_file_format(FileFormat::Glb),
        Some(MeshFormat::Gltf)
    );
    assert_eq!(MeshFormat::of_file_format(FileFormat::Step), None);
}

#[test]
fn a_mesh_tree_survives_a_serde_round_trip() {
    let document = read(OBJ.as_bytes());
    let json = serde_json::to_string(&document).unwrap();
    let back: MeshDocument = serde_json::from_str(&json).unwrap();
    assert_eq!(back, document);
    let tree = MeshParser::parse_tree(&binary_stl(&FACETS, &[])).unwrap();
    let json = serde_json::to_string(&tree).unwrap();
    assert_eq!(serde_json::from_str::<Tree>(&json).unwrap(), tree);
}

/// Reads every file in the directory `UAST_MESH_FIXTURES` names, as meshes
/// written by another tool, and checks each tree covers its file. Run with
/// `cargo test -p uast-mesh -- --ignored` after pointing the variable at a
/// folder of meshes.
#[test]
#[ignore = "needs a folder of meshes named by UAST_MESH_FIXTURES"]
fn reads_meshes_another_tool_wrote() {
    let folder = std::env::var("UAST_MESH_FIXTURES").expect("UAST_MESH_FIXTURES is set");
    let mut entries: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    entries.sort();
    assert!(!entries.is_empty());
    for path in entries {
        let bytes = std::fs::read(&path).unwrap();
        let format = path
            .extension()
            .and_then(|extension| extension.to_str())
            .and_then(FileFormat::of_extension)
            .and_then(MeshFormat::of_file_format)
            .expect("a mesh extension");
        let document = MeshParser::default()
            .read_as(format, &bytes)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        if format == MeshFormat::Gltf {
            crate::gltf_tests::assert_covers(&bytes, &document.tree);
        } else {
            assert_covers(&bytes, &document.tree);
        }
        eprintln!(
            "{}: {} vertices, {} faces",
            path.display(),
            document.vertices.len(),
            document.faces.len()
        );
    }
}
