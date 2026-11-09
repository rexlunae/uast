//! Behaviour of the glTF reader.

use uast_core::{AttributeValue, MeshNode, NodeId, Tree};

use crate::{
    AccessorType, ComponentType, GltfCollection, GltfDocument, GltfError, GltfIssue, GltfParser,
    GltfProperty, MeshFormat, MeshLimits, MeshParser, PrimitiveMode,
};

/// JSON's trivia: white space and the punctuation between values, which the
/// JSON dialect leaves to the spans of the containers around it.
fn trivia(byte: &u8) -> bool {
    byte.is_ascii_whitespace() || b"{}[],:".contains(byte)
}

/// Checks that the leaves, in pre-order, run through the file in order with
/// nothing between them but JSON's trivia: a GLB's header, chunk headers
/// and binary data are tokens, and the JSON is the JSON dialect's tree.
pub(crate) fn assert_covers(bytes: &[u8], tree: &Tree) {
    tree.check().unwrap();
    let mut at = 0usize;
    for id in tree.pre_order_ids() {
        let node = tree.node(id);
        if node.children.is_empty() {
            let start = node.span.start as usize;
            assert!(start >= at, "an overlap at {start}");
            assert!(
                bytes[at..start].iter().all(trivia),
                "a gap that is not trivia before {start}"
            );
            at = node.span.end as usize;
        }
    }
    assert!(bytes[at..].iter().all(trivia));
}

fn kinds(tree: &Tree, kind: MeshNode) -> Vec<NodeId> {
    tree.pre_order_ids()
        .into_iter()
        .filter(|&id| MeshNode::from_type(tree.node(id).node_type) == Some(kind))
        .collect()
}

fn attribute<'a>(tree: &'a Tree, id: NodeId, key: &str) -> Option<&'a AttributeValue> {
    tree.node(id).attribute(key)
}

fn encode(bytes: &[u8]) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let word = chunk.iter().enumerate().fold(0u32, |word, (i, &byte)| {
            word | u32::from(byte) << (16 - 8 * i)
        });
        for i in 0..=chunk.len() {
            out.push(ALPHABET[(word >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    while !out.len().is_multiple_of(4) {
        out.push('=');
    }
    out
}

/// One triangle: three float positions, then three unsigned-short indices
/// padded to four bytes. 44 bytes in all.
fn triangle_bytes() -> Vec<u8> {
    let mut bytes = Vec::new();
    for value in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
        bytes.extend(value.to_le_bytes());
    }
    for index in [0u16, 1, 2] {
        bytes.extend(index.to_le_bytes());
    }
    bytes.extend([0, 0]);
    bytes
}

/// The JSON of a one-triangle asset; `buffer` is its buffer object.
fn triangle_json(buffer: &str) -> String {
    format!(
        r#"{{
  "asset": {{"version": "2.0"}},
  "scene": 0,
  "scenes": [{{"nodes": [0]}}],
  "nodes": [{{"mesh": 0, "extras": {{"primitives": [{{}}]}}}}],
  "meshes": [{{"primitives": [{{"attributes": {{"POSITION": 0}}, "indices": 1}}]}}],
  "accessors": [
    {{"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3"}},
    {{"bufferView": 1, "componentType": 5123, "count": 3, "type": "SCALAR"}}
  ],
  "bufferViews": [
    {{"buffer": 0, "byteOffset": 0, "byteLength": 36}},
    {{"buffer": 0, "byteOffset": 36, "byteLength": 6}}
  ],
  "buffers": [{buffer}]
}}"#
    )
}

fn triangle_gltf() -> String {
    triangle_json(&format!(
        r#"{{"byteLength": 44, "uri": "data:application/octet-stream;base64,{}"}}"#,
        encode(&triangle_bytes())
    ))
}

/// A GLB file around `json` and `bin`, each padded as the format asks.
fn glb(json: &str, bin: Option<&[u8]>) -> Vec<u8> {
    let mut json = json.as_bytes().to_vec();
    while !json.len().is_multiple_of(4) {
        json.push(b' ');
    }
    let mut body = Vec::new();
    body.extend((json.len() as u32).to_le_bytes());
    body.extend(b"JSON");
    body.extend(&json);
    if let Some(bin) = bin {
        let mut bin = bin.to_vec();
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }
        body.extend((bin.len() as u32).to_le_bytes());
        body.extend(b"BIN\0");
        body.extend(&bin);
    }
    let mut file = b"glTF".to_vec();
    file.extend(2u32.to_le_bytes());
    file.extend(((body.len() + 12) as u32).to_le_bytes());
    file.extend(body);
    file
}

fn triangle_glb() -> Vec<u8> {
    glb(
        &triangle_json(r#"{"byteLength": 44}"#),
        Some(&triangle_bytes()),
    )
}

fn assert_triangle(document: &GltfDocument) {
    assert_eq!(document.primitives.len(), 1);
    let primitive = &document.primitives[0];
    assert_eq!(primitive.mode, PrimitiveMode::Triangles);
    assert_eq!(
        primitive.vertices,
        [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]
    );
    assert_eq!(primitive.faces, [vec![0, 1, 2]]);
    assert!(document.issues.is_empty(), "{:?}", document.issues);
    assert_eq!(
        document.accessors[0].component_type,
        Some(ComponentType::Float)
    );
    assert_eq!(
        document.accessors[1].accessor_type,
        Some(AccessorType::Scalar)
    );
    assert!(document.accessors.iter().all(|a| a.bounds_ok == Some(true)));
    assert!(
        document
            .buffer_views
            .iter()
            .all(|v| v.bounds_ok == Some(true))
    );
    assert!(document.buffers[0].loaded);
}

#[test]
fn a_gltf_document_is_its_json_retyped() {
    let source = triangle_gltf();
    let document = GltfParser::parse(source.as_bytes()).unwrap();
    assert!(!document.binary);
    assert_covers(source.as_bytes(), &document.tree);
    assert_triangle(&document);

    let tree = &document.tree;
    let root = tree.node(tree.root());
    assert_eq!(
        root.attribute("language").and_then(AttributeValue::as_text),
        Some("code:gltf")
    );
    let asset = kinds(tree, MeshNode::Asset);
    assert_eq!(asset, [root.children[0]]);
    assert_eq!(
        attribute(tree, asset[0], "binary"),
        Some(&AttributeValue::Flag(false))
    );
    for (kind, count) in [
        (MeshNode::Scene, 1),
        (MeshNode::SceneNode, 1),
        (MeshNode::Mesh, 1),
        (MeshNode::Primitive, 1),
        (MeshNode::Accessor, 2),
        (MeshNode::BufferView, 2),
        (MeshNode::Buffer, 1),
    ] {
        assert_eq!(kinds(tree, kind).len(), count, "{kind:?}");
    }
    let accessors = kinds(tree, MeshNode::Accessor);
    assert_eq!(
        attribute(tree, accessors[1], "index"),
        Some(&AttributeValue::Integer(1))
    );
    assert_eq!(
        attribute(tree, accessors[1], "bounds_ok"),
        Some(&AttributeValue::Flag(true))
    );
    // The accessor's span is its object as written.
    let span = tree.node(accessors[0]).span;
    assert!(source[span.start as usize..span.end as usize].starts_with(r#"{"bufferView": 0"#));
    let buffer = kinds(tree, MeshNode::Buffer)[0];
    assert_eq!(
        attribute(tree, buffer, "length_ok"),
        Some(&AttributeValue::Flag(true))
    );
}

#[test]
fn extras_are_data_even_when_they_look_like_gltf() {
    let document = GltfParser::parse(triangle_gltf().as_bytes()).unwrap();
    // The node's `extras` holds a `primitives` array; only the mesh's counts.
    assert_eq!(kinds(&document.tree, MeshNode::Primitive).len(), 1);
}

#[test]
fn a_glb_file_is_lossless_by_byte_span() {
    let bytes = triangle_glb();
    let document = GltfParser::parse(&bytes).unwrap();
    assert!(document.binary);
    assert_covers(&bytes, &document.tree);
    assert_triangle(&document);

    let tree = &document.tree;
    let asset = kinds(tree, MeshNode::Asset)[0];
    assert_eq!(tree.node(asset).span.end, bytes.len() as u64);
    assert_eq!(
        attribute(tree, asset, "length_ok"),
        Some(&AttributeValue::Flag(true))
    );
    let header = kinds(tree, MeshNode::Header)[0];
    assert_eq!(tree.node(header).span.end, 12);
    let chunks = kinds(tree, MeshNode::Chunk);
    let types: Vec<_> = chunks
        .iter()
        .map(|&chunk| attribute(tree, chunk, "chunk_type").and_then(AttributeValue::as_text))
        .collect();
    assert_eq!(types, [Some("JSON"), Some("BIN")]);
    // The JSON chunk's body is the JSON tree, at its offsets in the file.
    let accessors = kinds(tree, MeshNode::Accessor);
    let span = tree.node(accessors[0]).span;
    assert!(bytes[span.start as usize..].starts_with(br#"{"bufferView": 0"#));
    // The binary chunk's data is one token, padded to four bytes.
    let data = *tree.node(chunks[1]).children.last().unwrap();
    assert_eq!(tree.node(data).span.len(), 44);
}

#[test]
fn an_accessor_past_its_view_is_out_of_bounds() {
    let source = triangle_gltf().replace(
        r#""count": 3, "type": "VEC3""#,
        r#""count": 4, "type": "VEC3""#,
    );
    let document = GltfParser::parse(source.as_bytes()).unwrap();
    assert_eq!(document.accessors[0].bounds_ok, Some(false));
    assert!(document.issues.contains(&GltfIssue::AccessorOutOfBounds {
        offset: document.accessors[0].offset,
        accessor: 0,
    }));
    let accessor = kinds(&document.tree, MeshNode::Accessor)[0];
    assert_eq!(
        attribute(&document.tree, accessor, "bounds_ok"),
        Some(&AttributeValue::Flag(false))
    );
    // Geometry is read only from bytes inside their bounds.
    assert!(document.primitives.is_empty());
}

#[test]
fn a_stride_widens_the_reach_of_an_accessor() {
    let source = triangle_gltf().replace(
        r#""byteOffset": 0, "byteLength": 36}"#,
        r#""byteOffset": 0, "byteLength": 36, "byteStride": 16}"#,
    );
    let document = GltfParser::parse(source.as_bytes()).unwrap();
    // 2 * 16 + 12 = 44 bytes, past the view's 36.
    assert_eq!(document.accessors[0].bounds_ok, Some(false));
}

#[test]
fn a_view_past_its_buffer_is_out_of_bounds() {
    let source = triangle_gltf().replace(
        r#""byteOffset": 36, "byteLength": 6"#,
        r#""byteOffset": 40, "byteLength": 6"#,
    );
    let document = GltfParser::parse(source.as_bytes()).unwrap();
    assert_eq!(document.buffer_views[1].bounds_ok, Some(false));
    assert!(document.issues.iter().any(|issue| matches!(
        issue,
        GltfIssue::BufferViewOutOfBounds { buffer_view: 1, .. }
    )));
}

#[test]
fn references_and_values_are_checked() {
    let source = triangle_gltf()
        .replace(r#""mesh": 0"#, r#""mesh": 5"#)
        .replace(r#""componentType": 5123"#, r#""componentType": 1234"#)
        .replace(r#""nodes": [0]"#, r#""nodes": [0, 3]"#);
    let document = GltfParser::parse(source.as_bytes()).unwrap();
    let dangling: Vec<_> = document
        .issues
        .iter()
        .filter_map(|issue| match issue {
            GltfIssue::DanglingReference {
                collection, index, ..
            } => Some((*collection, *index)),
            _ => None,
        })
        .collect();
    assert_eq!(
        dangling,
        [(GltfCollection::Meshes, 5), (GltfCollection::Nodes, 3)]
    );
    assert!(document.issues.iter().any(|issue| matches!(
        issue,
        GltfIssue::InvalidValue {
            property: GltfProperty::ComponentType,
            ..
        }
    )));
    assert_eq!(document.accessors[1].component_type, None);
    assert_eq!(document.accessors[1].bounds_ok, None);
}

#[test]
fn a_buffer_is_checked_against_the_bytes_it_has() {
    let bytes = glb(
        &triangle_json(r#"{"byteLength": 48}"#),
        Some(&triangle_bytes()),
    );
    let document = GltfParser::parse(&bytes).unwrap();
    assert!(document.issues.contains(&GltfIssue::BufferLength {
        offset: document.buffers[0].offset,
        buffer: 0,
        declared: 48,
        actual: 44,
    }));
    let buffer = kinds(&document.tree, MeshNode::Buffer)[0];
    assert_eq!(
        attribute(&document.tree, buffer, "length_ok"),
        Some(&AttributeValue::Flag(false))
    );
}

#[test]
fn a_glb_longer_than_its_header_keeps_the_rest() {
    let mut bytes = triangle_glb();
    bytes.extend(b"junk");
    let document = GltfParser::parse(&bytes).unwrap();
    assert_covers(&bytes, &document.tree);
    assert!(document.issues.contains(&GltfIssue::GlbLength {
        declared: bytes.len() as u64 - 4,
        actual: bytes.len() as u64,
    }));
    let asset = kinds(&document.tree, MeshNode::Asset)[0];
    assert_eq!(
        attribute(&document.tree, asset, "length_ok"),
        Some(&AttributeValue::Flag(false))
    );
}

#[test]
fn a_glb_shorter_than_its_header_is_refused() {
    let bytes = triangle_glb();
    let short = &bytes[..bytes.len() - 4];
    assert_eq!(
        GltfParser::parse(short),
        Err(GltfError::Truncated {
            expected: bytes.len() as u64,
            actual: short.len() as u64,
        })
    );
    let mut cut = short.to_vec();
    cut[8..12].copy_from_slice(&(short.len() as u32).to_le_bytes());
    assert!(matches!(
        GltfParser::parse(&cut),
        Err(GltfError::Truncated { .. })
    ));
}

#[test]
fn only_gltf_2_is_read() {
    let source = triangle_gltf().replace(r#""version": "2.0""#, r#""version": "1.0""#);
    assert!(matches!(
        GltfParser::parse(source.as_bytes()),
        Err(GltfError::Unsupported { .. })
    ));
    let mut bytes = triangle_glb();
    bytes[4] = 1;
    assert_eq!(
        GltfParser::parse(&bytes),
        Err(GltfError::Unsupported {
            offset: 4,
            what: "a GLB version other than 2"
        })
    );
    assert!(matches!(
        GltfParser::parse(br#"{"meshes": []}"#),
        Err(GltfError::Shape { .. })
    ));
    assert!(matches!(
        GltfParser::parse(b"[1, 2]"),
        Err(GltfError::Shape { .. })
    ));
}

#[test]
fn a_glb_must_open_with_its_json_chunk() {
    let mut bytes = triangle_glb();
    bytes[16..20].copy_from_slice(b"BIN\0");
    assert_eq!(
        GltfParser::parse(&bytes),
        Err(GltfError::Shape {
            offset: 12,
            expected: "a JSON chunk"
        })
    );
}

#[test]
fn bad_json_reports_where_in_the_file() {
    let bytes = glb("{\"asset\": ", None);
    assert!(matches!(
        GltfParser::parse(&bytes),
        Err(GltfError::Json { base: 20, .. })
    ));
}

#[test]
fn strips_and_fans_are_triangles() {
    assert_eq!(
        PrimitiveMode::TriangleStrip.faces(&[0, 1, 2, 3]),
        [vec![0, 1, 2], vec![2, 1, 3]]
    );
    assert_eq!(
        PrimitiveMode::TriangleFan.faces(&[0, 1, 2, 3]),
        [vec![0, 1, 2], vec![0, 2, 3]]
    );
    assert!(PrimitiveMode::Lines.faces(&[0, 1]).is_empty());
}

#[test]
fn matrix_columns_are_aligned_to_four_bytes() {
    assert_eq!(
        AccessorType::Mat2.element_size(ComponentType::UnsignedByte),
        8
    );
    assert_eq!(
        AccessorType::Mat3.element_size(ComponentType::UnsignedByte),
        12
    );
    assert_eq!(AccessorType::Mat3.element_size(ComponentType::Short), 24);
    assert_eq!(AccessorType::Mat4.element_size(ComponentType::Float), 64);
    assert_eq!(AccessorType::Vec3.element_size(ComponentType::Float), 12);
}

#[test]
fn a_vertex_index_past_the_end_is_an_issue() {
    let mut data = triangle_bytes();
    data[40] = 7;
    let bytes = glb(&triangle_json(r#"{"byteLength": 44}"#), Some(&data));
    let document = GltfParser::parse(&bytes).unwrap();
    assert!(document.primitives.is_empty());
    assert!(
        document
            .issues
            .iter()
            .any(|issue| matches!(issue, GltfIssue::VertexIndexOutOfRange { index: 7, .. }))
    );
}

#[test]
fn the_decoded_elements_count_against_the_limit() {
    let limits = MeshLimits { max_items: 4 };
    assert!(matches!(
        GltfParser::with_limits(limits).read(triangle_gltf().as_bytes()),
        Err(GltfError::TooLarge { .. })
    ));
}

#[test]
fn the_mesh_parser_reads_gltf_as_one_mesh() {
    let bytes = triangle_glb();
    assert_eq!(MeshFormat::detect(&bytes), Some(MeshFormat::Gltf));
    assert_eq!(
        MeshFormat::detect(b"  {\"asset\": {}}"),
        Some(MeshFormat::Gltf)
    );
    let document = MeshParser::default().read(&bytes).unwrap();
    assert_eq!(document.format, MeshFormat::Gltf);
    assert_eq!(document.vertices.len(), 3);
    assert_eq!(document.faces, [vec![0, 1, 2]]);
    assert_eq!(
        MeshFormat::of_file_format(uast_core::FileFormat::Glb),
        Some(MeshFormat::Gltf)
    );
}

#[test]
fn a_binary_stl_whose_header_opens_with_gltf_is_still_stl() {
    let mut bytes = b"glTF".to_vec();
    bytes.resize(80, 0);
    bytes.extend(1u32.to_le_bytes());
    bytes.resize(134, 0);
    assert_eq!(MeshFormat::detect(&bytes), Some(MeshFormat::Stl));
    let document = MeshParser::default().read(&bytes).unwrap();
    assert_eq!(document.format, MeshFormat::Stl);
    assert_eq!(document.faces.len(), 1);
    // A GLB whose header and JSON chunk fit the file is a GLB whatever its
    // length, even with trailing bytes that make the length look like STL's.
    assert_eq!(MeshFormat::detect(&triangle_glb()), Some(MeshFormat::Gltf));
    let mut glb = glb(r#"{"asset":{"version":"2.0"}}"#, None);
    glb.resize(80, b' ');
    glb[8..12].copy_from_slice(&80u32.to_le_bytes());
    glb[12..16].copy_from_slice(&60u32.to_le_bytes());
    glb.extend([0, 0, 0, 0]);
    assert!(crate::stl::binary_length_matches(&glb));
    assert_eq!(MeshFormat::detect(&glb), Some(MeshFormat::Gltf));
    let document = MeshParser::default().read(&glb).unwrap();
    assert_eq!(document.format, MeshFormat::Gltf);

    // An STL header that spells a whole GLB header and chunk, but no glTF.
    let mut stl = b"glTF".to_vec();
    stl.extend(2u32.to_le_bytes());
    stl.extend(24u32.to_le_bytes());
    stl.extend(4u32.to_le_bytes());
    stl.extend(b"JSONabcd");
    stl.resize(80, 0);
    stl.extend(1u32.to_le_bytes());
    stl.resize(134, 0);
    let document = MeshParser::default().read(&stl).unwrap();
    assert_eq!(document.format, MeshFormat::Stl);
    assert_eq!(document.faces.len(), 1);
}

#[test]
fn an_accessor_without_a_buffer_view_is_zeros() {
    let source = triangle_gltf().replace(
        r#"{"bufferView": 0, "componentType": 5126"#,
        r#"{"componentType": 5126"#,
    );
    let document = GltfParser::parse(source.as_bytes()).unwrap();
    assert_eq!(document.accessors[0].bounds_ok, None);
    assert_eq!(document.primitives[0].vertices, [[0.0; 3]; 3]);
    assert_eq!(document.primitives[0].faces, [vec![0, 1, 2]]);
    // A `bufferView` that names no view is not zeros.
    let source = triangle_gltf().replace(r#"{"bufferView": 0,"#, r#"{"bufferView": 7,"#);
    let document = GltfParser::parse(source.as_bytes()).unwrap();
    assert!(document.primitives.is_empty());
}

#[test]
fn indices_that_name_no_accessor_give_no_faces() {
    let source = triangle_gltf().replace(r#""indices": 1"#, r#""indices": 9"#);
    let document = GltfParser::parse(source.as_bytes()).unwrap();
    assert!(document.primitives.is_empty());
    assert!(document.issues.contains(&GltfIssue::DanglingReference {
        offset: source.find(r#"9}]}]"#).unwrap() as u64,
        collection: GltfCollection::Accessors,
        index: 9,
    }));
}

#[test]
fn the_largest_buffer_length_does_not_overflow() {
    let bytes = glb(
        &triangle_json(r#"{"byteLength": 18446744073709551615}"#),
        Some(&triangle_bytes()),
    );
    let document = GltfParser::parse(&bytes).unwrap();
    assert!(
        document
            .issues
            .iter()
            .any(|issue| matches!(issue, GltfIssue::BufferLength { buffer: 0, .. }))
    );
}
