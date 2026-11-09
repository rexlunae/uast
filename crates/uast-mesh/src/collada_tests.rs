//! Tests of the COLLADA reader.

use uast_core::{AttributeValue, MeshNode, NodeType, Tree};

use crate::{ColladaError, ColladaIssue, ColladaParser, ColladaPrimitiveKind, UpAxis};

const DOCUMENT: &str = r##"<?xml version="1.0" encoding="utf-8"?>
<COLLADA xmlns="http://www.collada.org/2005/11/COLLADASchema" version="1.4.1">
  <asset>
    <unit name="inch" meter="0.0254"/>
    <up_axis>Z_UP</up_axis>
  </asset>
  <library_geometries>
    <geometry id="tri" name="Triangle">
      <mesh>
        <source id="tri-positions">
          <float_array id="tri-positions-array" count="12">0 0 0 1 0 0 0 1 0 0 0 1</float_array>
          <technique_common>
            <accessor source="#tri-positions-array" count="4" stride="3">
              <param name="X" type="float"/>
              <param name="Y" type="float"/>
              <param name="Z" type="float"/>
            </accessor>
          </technique_common>
        </source>
        <vertices id="tri-vertices">
          <input semantic="POSITION" source="#tri-positions"/>
        </vertices>
        <triangles count="2" material="mat">
          <input semantic="VERTEX" source="#tri-vertices" offset="0"/>
          <p>0 1 2 0 2 3</p>
        </triangles>
        <polylist count="2">
          <input semantic="VERTEX" source="#tri-vertices" offset="0"/>
          <vcount>3 4</vcount>
          <p>0 1 2 0 1 2 3</p>
        </polylist>
      </mesh>
    </geometry>
  </library_geometries>
  <library_visual_scenes>
    <visual_scene id="scene">
      <node id="root">
        <node id="child">
          <instance_geometry url="#tri"/>
        </node>
      </node>
    </visual_scene>
  </library_visual_scenes>
  <scene>
    <instance_visual_scene url="#scene"/>
  </scene>
</COLLADA>
"##;

fn kinds(tree: &Tree, kind: MeshNode) -> usize {
    tree.pre_order_ids()
        .into_iter()
        .filter(|&id| tree.node(id).node_type == kind.node_type())
        .count()
}

fn flags(tree: &Tree, kind: MeshNode, key: &str) -> Vec<bool> {
    tree.pre_order_ids()
        .into_iter()
        .filter(|&id| tree.node(id).node_type == kind.node_type())
        .map(|id| tree.node(id).attribute(key) == Some(&AttributeValue::Flag(true)))
        .collect()
}

fn assert_lossless(source: &str, tree: &Tree) {
    tree.check().unwrap();
    let mut rebuilt = String::new();
    for id in tree.pre_order_ids() {
        let node = tree.node(id);
        if node.node_type == NodeType::TOKEN {
            rebuilt.push_str(&source[node.span.start as usize..node.span.end as usize]);
        }
    }
    assert_eq!(rebuilt, source);
}

#[test]
fn reads_geometry_and_scenes() {
    let document = ColladaParser::parse(DOCUMENT).unwrap();
    assert_eq!(document.issues, []);
    assert_lossless(DOCUMENT, &document.tree);
    assert_eq!(document.version.as_deref(), Some("1.4.1"));
    assert_eq!(document.meter.to_string(), "0.0254");
    assert_eq!(
        document.unit,
        Some(uast_core::Unit::from_ucum("[in_i]").unwrap())
    );
    assert_eq!(document.up_axis, UpAxis::Z);
    assert_eq!(document.scene.as_deref(), Some("scene"));

    let [geometry] = &document.geometries[..] else {
        panic!("one geometry");
    };
    assert_eq!(geometry.id.as_deref(), Some("tri"));
    assert_eq!(geometry.name.as_deref(), Some("Triangle"));
    assert_eq!(geometry.sources.len(), 1);
    assert_eq!(geometry.sources[0].count, Some(4));
    assert_eq!(geometry.sources[0].stride, 3);
    let kinds_read: Vec<_> = geometry.primitives.iter().map(|p| p.kind).collect();
    assert_eq!(
        kinds_read,
        [
            ColladaPrimitiveKind::Triangles,
            ColladaPrimitiveKind::Polylist
        ]
    );
    assert_eq!(geometry.primitives[0].material.as_deref(), Some("mat"));

    let tree = &document.tree;
    assert_eq!(
        tree.node(tree.root()).attribute("language"),
        Some(&AttributeValue::Text("code:collada".into()))
    );
    assert_eq!(kinds(tree, MeshNode::Asset), 1);
    assert_eq!(kinds(tree, MeshNode::Header), 1);
    assert_eq!(kinds(tree, MeshNode::Group), 1);
    assert_eq!(kinds(tree, MeshNode::Mesh), 1);
    assert_eq!(kinds(tree, MeshNode::Accessor), 1);
    assert_eq!(kinds(tree, MeshNode::Scene), 1);
    assert_eq!(kinds(tree, MeshNode::SceneNode), 2);
    assert_eq!(flags(tree, MeshNode::Primitive, "count_ok"), [true, true]);
    assert_eq!(flags(tree, MeshNode::Primitive, "indices_ok"), [true, true]);
    assert_eq!(flags(tree, MeshNode::Accessor, "count_ok"), [true]);
}

#[test]
fn defaults_to_metres_and_y_up() {
    let source =
        r#"<COLLADA xmlns="http://www.collada.org/2008/03/COLLADASchema" version="1.5.0"/>"#;
    let document = ColladaParser::parse(source).unwrap();
    assert_eq!(document.meter.to_string(), "1");
    assert_eq!(
        document.unit,
        Some(uast_core::Unit::from_ucum("m").unwrap())
    );
    assert_eq!(document.up_axis, UpAxis::Y);
    assert_eq!(document.issues, []);
}

#[test]
fn flags_counts_the_values_do_not_bear_out() {
    let source = DOCUMENT
        .replace(r#"count="12""#, r#"count="13""#)
        .replace(r#"<triangles count="2""#, r#"<triangles count="3""#)
        .replace("<vcount>3 4</vcount>", "<vcount>3 3</vcount>");
    let document = ColladaParser::parse(&source).unwrap();
    let mismatches = document
        .issues
        .iter()
        .filter(|issue| matches!(issue, ColladaIssue::CountMismatch { .. }))
        .count();
    assert_eq!(mismatches, 3, "{:?}", document.issues);
    assert_eq!(
        flags(&document.tree, MeshNode::Accessor, "count_ok"),
        [false]
    );
    assert_eq!(
        flags(&document.tree, MeshNode::Primitive, "count_ok"),
        [false, false]
    );
}

#[test]
fn flags_an_accessor_reading_past_its_array() {
    let source = DOCUMENT.replace(r#"count="4" stride="3""#, r#"count="5" stride="3""#);
    let document = ColladaParser::parse(&source).unwrap();
    assert!(
        matches!(document.issues[..], [ColladaIssue::CountMismatch { .. }]),
        "{:?}",
        document.issues
    );
}

#[test]
fn flags_indices_past_their_source() {
    let source = DOCUMENT.replace("<p>0 1 2 0 2 3</p>", "<p>0 1 2 0 2 4</p>");
    let document = ColladaParser::parse(&source).unwrap();
    assert!(
        matches!(
            document.issues[..],
            [ColladaIssue::IndexOutOfRange { index: 4, .. }]
        ),
        "{:?}",
        document.issues
    );
    assert_eq!(
        flags(&document.tree, MeshNode::Primitive, "indices_ok"),
        [false, true]
    );
}

#[test]
fn flags_dangling_and_duplicate_ids() {
    let source = DOCUMENT
        .replace(r##"url="#tri""##, r##"url="#missing""##)
        .replace(r#"<node id="child">"#, r#"<node id="root">"#);
    let document = ColladaParser::parse(&source).unwrap();
    assert_eq!(document.issues.len(), 2, "{:?}", document.issues);
    assert!(document.issues.iter().any(|issue| matches!(
        issue,
        ColladaIssue::DuplicateId { id, .. } if id == "root"
    )));
    assert!(document.issues.iter().any(|issue| matches!(
        issue,
        ColladaIssue::DanglingReference { id, .. } if id == "missing"
    )));
}

#[test]
fn flags_strips_with_too_few_vertices() {
    let source = DOCUMENT.replace(
        "<triangles count=\"2\" material=\"mat\">\n          <input semantic=\"VERTEX\" source=\"#tri-vertices\" offset=\"0\"/>\n          <p>0 1 2 0 2 3</p>\n        </triangles>",
        "<tristrips count=\"2\">\n          <input semantic=\"VERTEX\" source=\"#tri-vertices\" offset=\"0\"/>\n          <p>0 1 2 3</p>\n          <p>0 1</p>\n        </tristrips>",
    );
    let document = ColladaParser::parse(&source).unwrap();
    assert!(
        matches!(document.issues[..], [ColladaIssue::CountMismatch { .. }]),
        "{:?}",
        document.issues
    );
    assert_eq!(
        document.geometries[0].primitives[0].kind,
        ColladaPrimitiveKind::Tristrips
    );
}

#[test]
fn reads_interleaved_inputs_by_offset() {
    let source = DOCUMENT.replace(
        "<triangles count=\"2\" material=\"mat\">\n          <input semantic=\"VERTEX\" source=\"#tri-vertices\" offset=\"0\"/>\n          <p>0 1 2 0 2 3</p>",
        "<triangles count=\"1\" material=\"mat\">\n          <input semantic=\"VERTEX\" source=\"#tri-vertices\" offset=\"0\"/>\n          <input semantic=\"NORMAL\" source=\"#tri-positions\" offset=\"1\"/>\n          <p>0 0 1 1 3 2</p>",
    );
    let document = ColladaParser::parse(&source).unwrap();
    assert_eq!(document.issues, []);
}

#[test]
fn fails_a_source_whose_count_is_not_a_number() {
    let source = DOCUMENT.replace(r#"count="12""#, r#"count="oops""#);
    let document = ColladaParser::parse(&source).unwrap();
    assert!(
        matches!(document.issues[..], [ColladaIssue::InvalidValue { .. }]),
        "{:?}",
        document.issues
    );
    assert_eq!(
        flags(&document.tree, MeshNode::Accessor, "count_ok"),
        [false]
    );
}

#[test]
fn fails_a_polylist_with_a_two_sided_or_unreadable_polygon() {
    let two = DOCUMENT.replace("<vcount>3 4</vcount>", "<vcount>2 5</vcount>");
    let document = ColladaParser::parse(&two).unwrap();
    assert!(
        matches!(document.issues[..], [ColladaIssue::CountMismatch { .. }]),
        "{:?}",
        document.issues
    );
    let unreadable = DOCUMENT.replace("<vcount>3 4</vcount>", "<vcount>three 4</vcount>");
    let document = ColladaParser::parse(&unreadable).unwrap();
    assert!(
        matches!(document.issues[..], [ColladaIssue::InvalidValue { .. }]),
        "{:?}",
        document.issues
    );
    assert_eq!(
        flags(&document.tree, MeshNode::Primitive, "count_ok"),
        [true, false]
    );
}

#[test]
fn checks_the_indices_of_polygons_with_holes() {
    let source = DOCUMENT.replace(
        "<polylist count=\"2\">\n          <input semantic=\"VERTEX\" source=\"#tri-vertices\" offset=\"0\"/>\n          <vcount>3 4</vcount>\n          <p>0 1 2 0 1 2 3</p>\n        </polylist>",
        "<polygons count=\"2\">\n          <input semantic=\"VERTEX\" source=\"#tri-vertices\" offset=\"0\"/>\n          <p>0 1 2</p>\n          <ph><p>0 1 2 3</p><h>0 1 9</h></ph>\n        </polygons>",
    );
    let document = ColladaParser::parse(&source).unwrap();
    assert!(
        matches!(
            document.issues[..],
            [ColladaIssue::IndexOutOfRange { index: 9, .. }]
        ),
        "{:?}",
        document.issues
    );
    assert_eq!(
        flags(&document.tree, MeshNode::Primitive, "indices_ok"),
        [true, false]
    );
    assert_eq!(
        flags(&document.tree, MeshNode::Primitive, "count_ok"),
        [true, true]
    );
}

#[test]
fn flags_an_input_offset_too_large_to_stride() {
    let source = DOCUMENT.replace(
        "<p>0 1 2 0 2 3</p>",
        "<input semantic=\"NORMAL\" source=\"#tri-positions\" offset=\"18446744073709551615\"/>\n          <p>0 1 2 0 2 3</p>",
    );
    let document = ColladaParser::parse(&source).unwrap();
    assert!(
        matches!(document.issues[..], [ColladaIssue::InvalidValue { .. }]),
        "{:?}",
        document.issues
    );
}

#[test]
fn flags_a_version_its_namespace_does_not_have() {
    let source = DOCUMENT.replace(r#"version="1.4.1""#, r#"version="2.0""#);
    let document = ColladaParser::parse(&source).unwrap();
    assert!(
        matches!(document.issues[..], [ColladaIssue::InvalidValue { .. }]),
        "{:?}",
        document.issues
    );
}

#[test]
fn flags_an_unknown_up_axis() {
    let source = DOCUMENT.replace("Z_UP", "W_UP");
    let document = ColladaParser::parse(&source).unwrap();
    assert!(matches!(
        document.issues[..],
        [ColladaIssue::InvalidValue { .. }]
    ));
    assert_eq!(document.up_axis, UpAxis::Y);
}

#[test]
fn refuses_other_documents() {
    assert_eq!(
        ColladaParser::parse("<model/>"),
        Err(ColladaError::NotCollada)
    );
    assert_eq!(
        ColladaParser::parse(r#"<COLLADA xmlns="urn:other"/>"#),
        Err(ColladaError::NotCollada)
    );
}

/// Reads every `.dae` document in the folder `UAST_COLLADA_FIXTURES` names,
/// such as assimp's test models, and prints the issues each has.
#[test]
#[ignore = "needs a folder of COLLADA documents named by UAST_COLLADA_FIXTURES"]
fn reads_collada_documents_other_tools_wrote() {
    let folder = std::env::var("UAST_COLLADA_FIXTURES").expect("UAST_COLLADA_FIXTURES");
    let mut paths: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("dae"))
        })
        .collect();
    paths.sort();
    assert!(!paths.is_empty());
    let mut failures = Vec::new();
    for path in &paths {
        let Ok(source) = std::fs::read_to_string(path) else {
            println!("{}: not UTF-8, skipped", path.display());
            continue;
        };
        match ColladaParser::parse(&source) {
            Ok(document) => {
                document.tree.check().unwrap();
                println!(
                    "{}: {} geometries, {} primitives, issues {:?}",
                    path.display(),
                    document.geometries.len(),
                    document
                        .geometries
                        .iter()
                        .map(|g| g.primitives.len())
                        .sum::<usize>(),
                    &document.issues[..document.issues.len().min(4)]
                );
            }
            Err(error) => failures.push(format!("{}: {error}", path.display())),
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}
