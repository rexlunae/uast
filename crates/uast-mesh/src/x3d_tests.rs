//! Tests of the X3D reader.

use uast_core::{AttributeValue, MeshNode, NodeType, Tree};

use crate::{X3dError, X3dGeometryKind, X3dIssue, X3dParser};

const SCENE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<X3D profile='Interchange' version='3.3'>
  <head>
    <meta name='title' content='Two shapes'/>
  </head>
  <Scene>
    <Transform DEF='Left' translation='-2 0 0'>
      <Shape>
        <Appearance><Material diffuseColor='1 0 0'/></Appearance>
        <IndexedFaceSet DEF='Quad' coordIndex='0 1 2 3 -1' colorIndex='0 1 0 1 -1'>
          <Coordinate DEF='Points' point='0 0 0, 1 0 0, 1 1 0, 0 1 0'/>
          <Color color='1 0 0 0 0 1'/>
        </IndexedFaceSet>
      </Shape>
    </Transform>
    <Group>
      <Shape>
        <IndexedLineSet coordIndex='0 2 -1 1 3'>
          <Coordinate USE='Points'/>
        </IndexedLineSet>
      </Shape>
      <Shape><Sphere radius='0.5'/></Shape>
    </Group>
    <TimeSensor DEF='Clock' loop='true'/>
    <ROUTE fromNode='Clock' fromField='fraction_changed' toNode='Left' toField='set_scale'/>
  </Scene>
</X3D>
"#;

fn kinds(tree: &Tree, kind: MeshNode) -> usize {
    tree.pre_order_ids()
        .into_iter()
        .filter(|&id| tree.node(id).node_type == kind.node_type())
        .count()
}

fn indices_ok(tree: &Tree) -> Vec<bool> {
    tree.pre_order_ids()
        .into_iter()
        .filter(|&id| tree.node(id).node_type == MeshNode::Primitive.node_type())
        .filter_map(|id| match tree.node(id).attribute("indices_ok") {
            Some(AttributeValue::Flag(ok)) => Some(*ok),
            _ => None,
        })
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
fn reads_the_scene_graph_and_geometry() {
    let document = X3dParser::parse(SCENE).unwrap();
    assert_eq!(document.issues, []);
    assert_lossless(SCENE, &document.tree);
    assert_eq!(document.profile, Some(crate::X3dProfile::Interchange));
    assert_eq!(document.version.as_deref(), Some("3.3"));
    let kinds_read: Vec<_> = document.geometries.iter().map(|g| g.kind).collect();
    assert_eq!(
        kinds_read,
        [
            X3dGeometryKind::IndexedFaceSet,
            X3dGeometryKind::IndexedLineSet,
            X3dGeometryKind::Sphere
        ]
    );
    assert_eq!(document.geometries[0].def.as_deref(), Some("Quad"));
    // The line set's points come through `USE`.
    let points: Vec<_> = document.geometries.iter().map(|g| g.points).collect();
    assert_eq!(points, [Some(4), Some(4), None]);

    let tree = &document.tree;
    assert_eq!(
        tree.node(tree.root()).attribute("language"),
        Some(&AttributeValue::Text("code:x3d".into()))
    );
    assert_eq!(kinds(tree, MeshNode::Asset), 1);
    assert_eq!(kinds(tree, MeshNode::Header), 1);
    assert_eq!(kinds(tree, MeshNode::Scene), 1);
    assert_eq!(kinds(tree, MeshNode::SceneNode), 2);
    assert_eq!(kinds(tree, MeshNode::Group), 3);
    assert_eq!(kinds(tree, MeshNode::Primitive), 3);
    assert_eq!(kinds(tree, MeshNode::Accessor), 2);
    assert_eq!(indices_ok(tree), [true, true]);
}

#[test]
fn flags_indices_past_their_points() {
    let source = SCENE.replace("coordIndex='0 2 -1 1 3'", "coordIndex='0 2 -1 1 4'");
    let document = X3dParser::parse(&source).unwrap();
    assert!(
        matches!(
            document.issues[..],
            [X3dIssue::IndexOutOfRange { index: 4, .. }]
        ),
        "{:?}",
        document.issues
    );
    assert_eq!(indices_ok(&document.tree), [true, false]);
}

#[test]
fn flags_colour_indices_that_do_not_fit() {
    // One index short of the coordinate indices, and past the two colours.
    let source = SCENE.replace("colorIndex='0 1 0 1 -1'", "colorIndex='0 1 2 -1'");
    let document = X3dParser::parse(&source).unwrap();
    assert!(
        matches!(
            document.issues[..],
            [
                X3dIssue::IndexCountMismatch { .. },
                X3dIssue::IndexOutOfRange { index: 2, .. }
            ]
        ),
        "{:?}",
        document.issues
    );
    assert_eq!(indices_ok(&document.tree), [false, true]);
}

#[test]
fn reads_colours_per_face() {
    let source = SCENE.replace(
        "colorIndex='0 1 0 1 -1'",
        "colorPerVertex='false' colorIndex='1'",
    );
    let document = X3dParser::parse(&source).unwrap();
    assert_eq!(document.issues, []);
}

#[test]
fn flags_uses_before_and_unlike_their_definitions() {
    let source = SCENE
        .replace("<Coordinate USE='Points'/>", "<Coordinate USE='Nowhere'/>")
        .replace("<Sphere radius='0.5'/>", "<Sphere USE='Quad'/>");
    let document = X3dParser::parse(&source).unwrap();
    assert!(
        matches!(
            &document.issues[..],
            [
                X3dIssue::UndefinedUse { name: a, .. },
                X3dIssue::UseTypeMismatch { name: b, .. }
            ] if a == "Nowhere" && b == "Quad"
        ),
        "{:?}",
        document.issues
    );
}

#[test]
fn flags_duplicate_definitions_and_dangling_routes() {
    let source = SCENE
        .replace("<Group>", "<Group DEF='Left'>")
        .replace("toNode='Left'", "toNode='Right'");
    let document = X3dParser::parse(&source).unwrap();
    assert!(
        matches!(
            &document.issues[..],
            [
                X3dIssue::DuplicateDef { name: a, .. },
                X3dIssue::UndefinedUse { name: b, .. }
            ] if a == "Left" && b == "Right"
        ),
        "{:?}",
        document.issues
    );
}

#[test]
fn reads_a_prototype_body_as_its_own_scope() {
    let source = SCENE.replace(
        "<TimeSensor",
        "<ProtoDeclare name='Box2'><ProtoBody><Transform DEF='Left'/><Shape><Box USE='Left'/></Shape></ProtoBody></ProtoDeclare>\n    <TimeSensor",
    );
    let document = X3dParser::parse(&source).unwrap();
    // `Left` is defined again only inside the body, where the `Box` uses it
    // as the wrong type.
    assert!(
        matches!(&document.issues[..], [X3dIssue::UseTypeMismatch { name, .. }] if name == "Left"),
        "{:?}",
        document.issues
    );
}

#[test]
fn lets_routes_name_imported_nodes() {
    let source = SCENE.replace(
        "<TimeSensor",
        "<Inline DEF='Other' url='\"other.x3d\"'/>\n    <IMPORT inlineDEF='Other' exportedDEF='Spin'/>\n    <IMPORT inlineDEF='Other' exportedDEF='Glow' AS='Light'/>\n    <ROUTE fromNode='Spin' fromField='value_changed' toNode='Light' toField='set_on'/>\n    <TimeSensor",
    );
    let document = X3dParser::parse(&source).unwrap();
    assert_eq!(document.issues, []);
}

#[test]
fn leaves_points_a_prototype_supplies_unchecked() {
    let source = SCENE.replace(
        "<TimeSensor",
        "<ProtoDeclare name='Face'><ProtoInterface><field accessType='initializeOnly' name='points' type='MFVec3f'/></ProtoInterface><ProtoBody><Shape><IndexedFaceSet coordIndex='0 1 2 3'><Coordinate><IS><connect nodeField='point' protoField='points'/></IS></Coordinate></IndexedFaceSet></Shape></ProtoBody></ProtoDeclare>\n    <TimeSensor",
    );
    let document = X3dParser::parse(&source).unwrap();
    assert_eq!(document.issues, []);
    assert_eq!(document.geometries.last().unwrap().points, None);
}

#[test]
fn flags_colour_indices_whose_faces_end_elsewhere() {
    let source = SCENE.replace("colorIndex='0 1 0 1 -1'", "colorIndex='0 1 -1 0 1'");
    let document = X3dParser::parse(&source).unwrap();
    assert!(
        matches!(document.issues[..], [X3dIssue::IndexCountMismatch { .. }]),
        "{:?}",
        document.issues
    );
}

#[test]
fn checks_points_beside_an_unrelated_connection() {
    let source = SCENE.replace(
        "<TimeSensor",
        "<ProtoDeclare name='Face'><ProtoInterface><field accessType='inputOutput' name='info' type='SFNode'/></ProtoInterface><ProtoBody><Shape><IndexedFaceSet coordIndex='0 1 2 3'><Coordinate point='0 0 0 1 0 0 0 1 0'><IS><connect nodeField='metadata' protoField='info'/></IS></Coordinate></IndexedFaceSet></Shape></ProtoBody></ProtoDeclare>\n    <TimeSensor",
    );
    let document = X3dParser::parse(&source).unwrap();
    assert!(
        matches!(
            document.issues[..],
            [X3dIssue::IndexOutOfRange { index: 3, .. }]
        ),
        "{:?}",
        document.issues
    );
}

#[test]
fn gives_no_verdict_on_indices_a_prototype_supplies() {
    let source = SCENE.replace(
        "<TimeSensor",
        "<ProtoDeclare name='Face'><ProtoInterface><field accessType='initializeOnly' name='indices' type='MFInt32'/></ProtoInterface><ProtoBody><Shape><IndexedFaceSet coordIndex='0 1 9'><IS><connect nodeField='coordIndex' protoField='indices'/></IS><Coordinate point='0 0 0 1 0 0 0 1 0'/></IndexedFaceSet></Shape></ProtoBody></ProtoDeclare>\n    <TimeSensor",
    );
    let document = X3dParser::parse(&source).unwrap();
    assert_eq!(document.issues, []);
    assert_eq!(indices_ok(&document.tree), [true, true]);
}

#[test]
fn flags_an_unknown_profile() {
    let source = SCENE.replace("profile='Interchange'", "profile='Everything'");
    let document = X3dParser::parse(&source).unwrap();
    assert_eq!(document.profile, None);
    assert!(matches!(
        document.issues[..],
        [X3dIssue::InvalidValue { .. }]
    ));
}

#[test]
fn checks_colour_indices_beside_supplied_coordinate_indices() {
    let source = SCENE.replace(
        "<TimeSensor",
        "<ProtoDeclare name='Face'><ProtoInterface><field accessType='initializeOnly' name='indices' type='MFInt32'/></ProtoInterface><ProtoBody><Shape><IndexedFaceSet colorPerVertex='false' colorIndex='2'><IS><connect nodeField='coordIndex' protoField='indices'/></IS><Coordinate point='0 0 0 1 0 0 0 1 0'/><Color color='1 0 0'/></IndexedFaceSet></Shape></ProtoBody></ProtoDeclare>\n    <TimeSensor",
    );
    let document = X3dParser::parse(&source).unwrap();
    assert!(
        matches!(
            document.issues[..],
            [X3dIssue::IndexOutOfRange { index: 2, .. }]
        ),
        "{:?}",
        document.issues
    );
}

#[test]
fn serializes_profiles_by_their_x3d_names() {
    use crate::X3dProfile;
    for profile in X3dProfile::ALL {
        let json = serde_json::to_string(&profile).unwrap();
        assert_eq!(json, format!("\"{}\"", profile.name()));
        assert_eq!(serde_json::from_str::<X3dProfile>(&json).unwrap(), profile);
    }
}

#[test]
fn flags_points_that_are_not_triples() {
    let source = SCENE.replace("0 1 0'/>", "0 1 0 5'/>");
    let document = X3dParser::parse(&source).unwrap();
    assert!(
        matches!(document.issues[..], [X3dIssue::InvalidValue { .. }]),
        "{:?}",
        document.issues
    );
}

#[test]
fn refuses_other_documents() {
    assert_eq!(X3dParser::parse("<COLLADA/>"), Err(X3dError::NotX3d));
}

/// Reads every `.x3d` document under the folder `UAST_X3D_FIXTURES` names,
/// such as assimp's X3D test models or create3000's library, and prints the
/// issues each has.
#[test]
#[ignore = "needs a folder of X3D documents named by UAST_X3D_FIXTURES"]
fn reads_x3d_documents_other_tools_wrote() {
    fn collect(folder: &std::path::Path, paths: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                collect(&path, paths);
            } else if path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("x3d"))
            {
                paths.push(path);
            }
        }
    }
    let folder = std::env::var("UAST_X3D_FIXTURES").expect("UAST_X3D_FIXTURES");
    let mut paths = Vec::new();
    collect(std::path::Path::new(&folder), &mut paths);
    paths.sort();
    assert!(!paths.is_empty());
    let (mut clean, mut failures) = (0, Vec::new());
    for path in &paths {
        // Files that are not UTF-8 are read as the Latin-1 their
        // declarations name.
        let bytes = std::fs::read(path).unwrap();
        let source = String::from_utf8(bytes.clone())
            .unwrap_or_else(|_| bytes.iter().map(|&byte| char::from(byte)).collect());
        match X3dParser::parse(&source) {
            Ok(document) => {
                document.tree.check().unwrap();
                if document.issues.is_empty() {
                    clean += 1;
                } else {
                    println!(
                        "{}: {} geometries, issues {:?}",
                        path.display(),
                        document.geometries.len(),
                        &document.issues[..document.issues.len().min(4)]
                    );
                }
            }
            Err(error) => failures.push(format!("{}: {error}", path.display())),
        }
    }
    println!("{clean} of {} read with no issues", paths.len());
    assert!(failures.is_empty(), "{failures:#?}");
}
