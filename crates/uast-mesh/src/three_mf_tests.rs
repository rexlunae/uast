//! Tests of the 3MF reader.

use uast_core::{AttributeValue, MeshNode, NodeType, Tree};

use crate::zip_archive::crc32;
use crate::{ThreeMfError, ThreeMfIssue, ThreeMfObjectType, ThreeMfParser};

const MODEL: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<model unit="inch" xml:lang="en-US" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">
  <metadata name="Title">Tetrahedron</metadata>
  <resources>
    <object id="1" type="model" name="tetra">
      <mesh>
        <vertices>
          <vertex x="0" y="0" z="0"/>
          <vertex x="1" y="0" z="0"/>
          <vertex x="0" y="1" z="0"/>
          <vertex x="0" y="0" z="1.5e1"/>
        </vertices>
        <triangles>
          <triangle v1="0" v2="2" v3="1"/>
          <triangle v1="0" v2="1" v3="3"/>
          <triangle v1="1" v2="2" v3="3"/>
          <triangle v1="0" v2="3" v3="2"/>
        </triangles>
      </mesh>
    </object>
    <object id="2" type="model">
      <components>
        <component objectid="1" transform="1 0 0 0 1 0 0 0 1 10 0 0"/>
      </components>
    </object>
  </resources>
  <build>
    <item objectid="2" transform="1 0 0 0 1 0 0 0 1 0 0 5"/>
  </build>
</model>
"#;

fn kinds(tree: &Tree, kind: MeshNode) -> usize {
    tree.pre_order_ids()
        .into_iter()
        .filter(|&id| tree.node(id).node_type == kind.node_type())
        .count()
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

/// A zip archive of `(name, content, deflate)` entries.
fn zip(entries: &[(&str, &[u8], bool)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, content, deflate) in entries {
        let stored = if *deflate {
            miniz_oxide::deflate::compress_to_vec(content, 6)
        } else {
            content.to_vec()
        };
        let method: u16 = if *deflate { 8 } else { 0 };
        let header = out.len() as u32;
        let mut fixed = Vec::new();
        fixed.extend_from_slice(&20u16.to_le_bytes()); // version needed
        fixed.extend_from_slice(&0u16.to_le_bytes()); // flags
        fixed.extend_from_slice(&method.to_le_bytes());
        fixed.extend_from_slice(&[0; 4]); // time and date
        fixed.extend_from_slice(&crc32(content).to_le_bytes());
        fixed.extend_from_slice(&(stored.len() as u32).to_le_bytes());
        fixed.extend_from_slice(&(content.len() as u32).to_le_bytes());
        fixed.extend_from_slice(&(name.len() as u16).to_le_bytes());
        fixed.extend_from_slice(&0u16.to_le_bytes()); // extra
        out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        out.extend_from_slice(&fixed);
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(&stored);
        central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes()); // version made by
        central.extend_from_slice(&fixed);
        central.extend_from_slice(&[0; 2]); // comment length
        central.extend_from_slice(&[0; 4]); // disk, internal attributes
        central.extend_from_slice(&[0; 4]); // external attributes
        central.extend_from_slice(&header.to_le_bytes());
        central.extend_from_slice(name.as_bytes());
    }
    let start = out.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&[0; 4]);
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&(central.len() as u32).to_le_bytes());
    out.extend_from_slice(&start.to_le_bytes());
    out.extend_from_slice(&[0; 2]);
    out
}

const RELS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Target="/3D/part.model" Id="rel0" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/>
</Relationships>"#;

#[test]
fn a_3mf_model_is_read_into_the_mesh_dialect() {
    let document = ThreeMfParser::parse_model(MODEL).unwrap();
    let tree = &document.tree;
    assert_lossless(MODEL, tree);
    assert_eq!(document.issues, []);
    assert_eq!(
        tree.node(tree.root()).attribute("language"),
        Some(&AttributeValue::Text("code:3mf".into()))
    );
    assert_eq!(document.unit.to_ucum().unwrap(), "[in_i]");
    assert_eq!(kinds(tree, MeshNode::Mesh), 1);
    assert_eq!(kinds(tree, MeshNode::Group), 2);
    assert_eq!(kinds(tree, MeshNode::Vertex), 4);
    assert_eq!(kinds(tree, MeshNode::Face), 4);
    assert_eq!(kinds(tree, MeshNode::Scene), 1);
    assert_eq!(kinds(tree, MeshNode::SceneNode), 2);

    let tetra = &document.objects[0];
    assert_eq!(
        (tetra.id, tetra.object_type, tetra.name.as_deref()),
        (1, ThreeMfObjectType::Model, Some("tetra"))
    );
    assert_eq!((tetra.vertices, tetra.triangles), (4, 4));
    assert_eq!(tree.node(tetra.node).node_type, MeshNode::Group.node_type());
    let component = &document.objects[1].components[0];
    assert_eq!(component.object_id, 1);
    assert_eq!(component.transform.as_ref().unwrap()[9].to_string(), "10");
    assert_eq!(
        tree.node(component.node).node_type,
        MeshNode::SceneNode.node_type()
    );
    let item = &document.items[0];
    assert_eq!(item.object_id, 2);
    assert_eq!(item.transform.as_ref().unwrap()[11].to_string(), "5");
    assert_eq!(
        tree.node(item.node).attribute("reference_ok"),
        Some(&AttributeValue::Flag(true))
    );
}

#[test]
fn broken_3mf_rules_are_issues() {
    let source = MODEL
        .replace(r#"v1="1" v2="2" v3="3""#, r#"v1="1" v2="9" v3="3""#)
        .replace(r#"v1="0" v2="3" v3="2""#, r#"v1="0" v2="3" v3="3""#)
        .replace(r#"<object id="2""#, r#"<object id="1""#)
        .replace(r#"component objectid="1""#, r#"component objectid="7""#)
        .replace(r#"<item objectid="2""#, r#"<item objectid="8""#)
        .replace(r#"z="1.5e1""#, r#"z="up""#)
        .replace(r#"unit="inch""#, r#"unit="furlong""#);
    let document = ThreeMfParser::parse_model(&source).unwrap();
    assert_lossless(&source, &document.tree);
    let at = |text: &str| source.find(text).unwrap() as u64;
    assert_eq!(
        document.issues,
        [
            ThreeMfIssue::InvalidValue {
                offset: at(r#"unit="furlong""#)
            },
            ThreeMfIssue::InvalidValue {
                offset: at(r#"z="up""#)
            },
            ThreeMfIssue::VertexIndexOutOfRange {
                offset: at(r#"v2="9""#),
                index: 9
            },
            ThreeMfIssue::DegenerateTriangle {
                offset: at(r#"<triangle v1="0" v2="3" v3="3""#)
            },
            ThreeMfIssue::DuplicateId {
                offset: source.rfind(r#"id="1""#).unwrap() as u64,
                id: 1
            },
            ThreeMfIssue::DanglingReference {
                offset: at(r#"objectid="7""#),
                id: 7
            },
            ThreeMfIssue::DanglingReference {
                offset: at(r#"objectid="8""#),
                id: 8
            },
        ]
    );
    assert_eq!(document.unit.to_ucum().unwrap(), "mm");

    // A required id that is missing is an issue, not a silent omission.
    let source = MODEL.replace(r#"<object id="2" type="model">"#, "<object>");
    let document = ThreeMfParser::parse_model(&source).unwrap();
    assert!(document.issues.contains(&ThreeMfIssue::InvalidValue {
        offset: source.find("<object>").unwrap() as u64
    }));
}

#[test]
fn a_3mf_package_is_unzipped_to_its_model_part() {
    let package = zip(&[
        ("[Content_Types].xml", b"<Types/>", false),
        ("_rels/.rels", RELS.as_bytes(), false),
        ("3D/part.model", MODEL.as_bytes(), true),
    ]);
    let document = ThreeMfParser::parse(&package).unwrap();
    assert_eq!(document.part.as_deref(), Some("/3D/part.model"));
    assert_eq!(document.objects.len(), 2);
    assert_lossless(MODEL, &document.tree);

    // A comment holding an end-of-directory signature does not hide the
    // real record.
    let mut commented = zip(&[("3D/3dmodel.model", MODEL.as_bytes(), false)]);
    let length = commented.len();
    let comment: Vec<u8> = [&b"PK\x05\x06"[..], &[0; 26]].concat();
    commented[length - 2..].copy_from_slice(&(comment.len() as u16).to_le_bytes());
    commented.extend_from_slice(&comment);
    assert_eq!(ThreeMfParser::parse(&commented).unwrap().objects.len(), 2);

    // Without relationships, the conventional part name is used.
    let package = zip(&[("3D/3dmodel.model", MODEL.as_bytes(), false)]);
    let document = ThreeMfParser::parse(&package).unwrap();
    assert_eq!(document.part.as_deref(), Some("/3D/3dmodel.model"));
}

#[test]
fn unreadable_3mf_is_an_error() {
    assert_eq!(ThreeMfParser::parse(b"solid x"), Err(ThreeMfError::NotZip));
    let package = zip(&[("other.txt", b"hello", false)]);
    assert_eq!(
        ThreeMfParser::parse(&package),
        Err(ThreeMfError::MissingModel)
    );
    let mut package = zip(&[("3D/3dmodel.model", MODEL.as_bytes(), true)]);
    // Damage the deflated data, past the 30-byte header and the name.
    package[30 + 16 + 4] ^= 0xFF;
    assert!(matches!(
        ThreeMfParser::parse(&package),
        Err(ThreeMfError::Corrupt { .. })
    ));
    // A change that keeps the length is caught by the CRC.
    let stored = zip(&[("3D/3dmodel.model", MODEL.as_bytes(), false)]);
    let mut changed = stored.clone();
    let at = 30 + 16 + MODEL.find(r#"x="1""#).unwrap() + 3;
    changed[at] = b'9';
    assert!(matches!(
        ThreeMfParser::parse(&changed),
        Err(ThreeMfError::Corrupt { .. })
    ));
    // A part that claims more than 256 MiB is refused before inflating.
    let mut huge = stored;
    let central = huge.len() - 22 - (46 + 16);
    huge[central + 24..central + 28].copy_from_slice(&u32::MAX.to_le_bytes());
    assert_eq!(
        ThreeMfParser::parse(&huge),
        Err(ThreeMfError::TooLarge {
            size: u64::from(u32::MAX)
        })
    );
    assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    assert_eq!(
        ThreeMfParser::parse_model("<model/>"),
        Err(ThreeMfError::NotModel)
    );
    assert!(matches!(
        ThreeMfParser::parse_model("<model"),
        Err(ThreeMfError::Xml(_))
    ));
}

/// Reads every `.3mf` package in the folder `UAST_3MF_FIXTURES` names, such
/// as the 3MF Consortium's samples, and requires each to read with no issues.
#[test]
#[ignore = "needs a folder of 3MF packages named by UAST_3MF_FIXTURES"]
fn reads_3mf_packages_other_tools_wrote() {
    let folder = std::env::var("UAST_3MF_FIXTURES").expect("UAST_3MF_FIXTURES");
    let mut paths: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "3mf"))
        .collect();
    paths.sort();
    assert!(!paths.is_empty());
    let mut failures = Vec::new();
    for path in &paths {
        match ThreeMfParser::parse(&std::fs::read(path).unwrap()) {
            Ok(document) => {
                document.tree.check().unwrap();
                println!(
                    "{}: {} objects, {} items, {} triangles",
                    path.display(),
                    document.objects.len(),
                    document.items.len(),
                    document.objects.iter().map(|o| o.triangles).sum::<usize>()
                );
                if !document.issues.is_empty() {
                    failures.push(format!(
                        "{}: {:?}",
                        path.display(),
                        &document.issues[..document.issues.len().min(3)]
                    ));
                }
            }
            Err(error) => failures.push(format!("{}: {error}", path.display())),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
