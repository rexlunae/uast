//! Tests of the STEP and IGES readers.

use uast_core::{AttributeValue, CadNode, NodeId, NodeType, Tree};

use crate::{
    CadError, CadIssue, IgesParser, IgesSection, IgesVersion, StepHeaderEntity, StepParser,
    StepSchema,
};

fn kinds(tree: &Tree, kind: CadNode) -> Vec<NodeId> {
    tree.pre_order_ids()
        .into_iter()
        .filter(|&id| CadNode::from_type(tree.node(id).node_type) == Some(kind))
        .collect()
}

fn text<'a>(tree: &'a Tree, id: NodeId, key: &str) -> Option<&'a str> {
    tree.node(id)
        .attribute(key)
        .and_then(AttributeValue::as_text)
}

/// The tokens, in order, spell the file: re-typing loses nothing.
fn assert_lossless(source: &[u8], tree: &Tree) {
    tree.check().unwrap();
    let mut rebuilt = Vec::new();
    for id in tree.pre_order_ids() {
        let node = tree.node(id);
        if node.node_type == NodeType::TOKEN {
            rebuilt.extend_from_slice(&source[node.span.start as usize..node.span.end as usize]);
        }
    }
    assert_eq!(rebuilt, source);
}

/// The token at a byte offset.
fn token_at(tree: &Tree, offset: usize) -> NodeId {
    tree.pre_order_ids()
        .into_iter()
        .find(|&id| {
            let node = tree.node(id);
            node.node_type == NodeType::TOKEN && node.span.start as usize == offset
        })
        .unwrap()
}

const STEP: &str = "ISO-10303-21;
HEADER;
/* written by hand */
FILE_DESCRIPTION(('A bracket'),'2;1');
FILE_NAME('bracket.stp','2026-11-09T12:00:00',('Ada'),(''),'uast','by hand',$);
FILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }'));
ENDSEC;
DATA;
#1 = CARTESIAN_POINT('',(0.,0.,-1.5E-3));
#2 = DIRECTION('z',(0.,0.,1.));
#3 = AXIS2_PLACEMENT_3D('',#1,#2,#9);
#4 = ( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.) );
#5 = PRODUCT('caf\\X2\\00E9\\X0\\','it''s',\"0F\",(#4,#3));
#6 = MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#4);
ENDSEC;
END-ISO-10303-21;
";

#[test]
fn step_instances_are_read_and_references_resolved() {
    let document = StepParser::parse(STEP.as_bytes()).unwrap();
    let tree = &document.tree;
    assert_lossless(STEP.as_bytes(), tree);
    assert_eq!(
        tree.node(tree.root())
            .attribute("language")
            .and_then(AttributeValue::as_text),
        Some("code:step@ap214")
    );
    assert_eq!(document.schema, Some(StepSchema::Ap214));

    let header = &document.header;
    assert_eq!(header.description, ["A bracket"]);
    assert_eq!(header.implementation_level.as_deref(), Some("2;1"));
    assert_eq!(header.name.as_deref(), Some("bracket.stp"));
    assert_eq!(header.authors, ["Ada"]);
    assert!(header.organizations.is_empty());
    assert_eq!(header.originating_system.as_deref(), Some("by hand"));
    assert_eq!(header.authorization, None);

    let numbers: Vec<u64> = document.instances.iter().map(|i| i.instance).collect();
    assert_eq!(numbers, [1, 2, 3, 4, 5, 6]);
    assert_eq!(
        document.instances[3].entities,
        ["LENGTH_UNIT", "NAMED_UNIT", "SI_UNIT"]
    );
    assert_eq!(
        text(tree, document.instances[0].node, "entity"),
        Some("CARTESIAN_POINT")
    );
    // A complex instance names its entities in its records, not itself.
    assert_eq!(text(tree, document.instances[3].node, "entity"), None);
    assert_eq!(kinds(tree, CadNode::Instance).len(), 6);
    assert_eq!(kinds(tree, CadNode::Section).len(), 2);
    let typed = kinds(tree, CadNode::Typed);
    assert_eq!(typed.len(), 1);
    assert_eq!(text(tree, typed[0], "type"), Some("LENGTH_MEASURE"));

    // `#1` in #3 points at #1's node; `#9` is declared nowhere.
    let reference = token_at(tree, STEP.find("#1,#2").unwrap());
    assert_eq!(
        tree.node(reference).attribute("target"),
        Some(&AttributeValue::NodeRef(document.instances[0].node))
    );
    assert_eq!(
        tree.node(reference).attribute("instance"),
        Some(&AttributeValue::Integer(1))
    );
    let dangling = STEP.find("#9").unwrap();
    assert_eq!(
        tree.node(token_at(tree, dangling)).attribute("target"),
        None
    );
    assert_eq!(
        document.issues,
        [CadIssue::DanglingReference {
            offset: dangling as u64,
            instance: 9
        }]
    );

    // Strings keep their bytes and carry the text they decode to when it differs.
    let cafe = token_at(tree, STEP.find("'caf").unwrap());
    assert_eq!(text(tree, cafe, "value"), Some("café"));
    let empty = token_at(tree, STEP.find("''").unwrap());
    assert_eq!(text(tree, empty, "value"), None);
    assert_eq!(
        document.instance(5).map(|i| i.offset),
        STEP.find("#5 =").map(|o| o as u64)
    );
}

#[test]
fn broken_step_rules_are_issues() {
    let source = "ISO-10303-21;
HEADER;
FILE_DESCRIPTION((''),'2;1');
FILE_SCHEMA((42));
ENDSEC;
DATA;
#1 = POINT('\\Q\\');
#1 = POINT(#1);
ENDSEC;
END-ISO-10303-21;";
    let document = StepParser::parse(source.as_bytes()).unwrap();
    assert_lossless(source.as_bytes(), &document.tree);
    assert_eq!(document.schema, None);
    assert_eq!(
        document
            .tree
            .node(document.tree.root())
            .attribute("language"),
        Some(&AttributeValue::Text("code:step".into()))
    );
    assert_eq!(
        document.issues,
        [
            CadIssue::MissingHeaderEntity {
                offset: source.find("HEADER").unwrap() as u64,
                entity: StepHeaderEntity::FileName
            },
            CadIssue::InvalidValue {
                offset: source.find("FILE_SCHEMA").unwrap() as u64
            },
            CadIssue::InvalidString {
                offset: source.find("'\\Q").unwrap() as u64
            },
            CadIssue::DuplicateInstance {
                offset: source.rfind("#1 =").unwrap() as u64,
                instance: 1
            },
        ]
    );
    // The duplicate's self-reference resolves to the first #1.
    let reference = token_at(&document.tree, source.find("(#1)").unwrap() + 1);
    assert_eq!(
        document.tree.node(reference).attribute("target"),
        Some(&AttributeValue::NodeRef(document.instances[0].node))
    );
}

#[test]
fn step_reference_and_anchor_sections_are_read() {
    let source = "ISO-10303-21;
HEADER;
FILE_DESCRIPTION((''),'3;1');
FILE_NAME('','',(''),(''),'','','');
FILE_SCHEMA(('IFC4'));
ENDSEC;
ANCHOR;
<wall> = #2;
ENDSEC;
REFERENCE;
#1 = <other.ifc#site>;
ENDSEC;
DATA('main',('IFC4'));
#2 = IFCWALL('id',#1,$,*,.T.,@NAME);
ENDSEC;
END-ISO-10303-21;
";
    let document = StepParser::parse(source.as_bytes()).unwrap();
    assert_lossless(source.as_bytes(), &document.tree);
    assert_eq!(document.schema, Some(StepSchema::Ifc4));
    assert_eq!(document.issues, []);
    assert!(document.instances[0].entities.is_empty());
    let anchor = token_at(&document.tree, source.find("#2;").unwrap());
    assert_eq!(
        document.tree.node(anchor).attribute("target"),
        Some(&AttributeValue::NodeRef(document.instances[1].node))
    );
    let keywords: Vec<_> = kinds(&document.tree, CadNode::Section)
        .into_iter()
        .map(|id| text(&document.tree, id, "keyword").unwrap().to_string())
        .collect();
    assert_eq!(keywords, ["HEADER", "ANCHOR", "REFERENCE", "DATA"]);
}

#[test]
fn unreadable_step_is_an_error() {
    assert_eq!(StepParser::parse(b"HEADER;"), Err(CadError::NotStep));
    assert_eq!(
        StepParser::parse(b"ISO-10303-21;\nHEADER;\n"),
        Err(CadError::Unterminated { offset: 22 })
    );
    assert_eq!(
        StepParser::parse(b"ISO-10303-21;\nDATA;\n#1 = A('x);"),
        Err(CadError::Unterminated { offset: 27 })
    );
    assert_eq!(
        StepParser::parse(b"ISO-10303-21;\nDATA;\n#1 = A(,);"),
        Err(CadError::Unexpected { offset: 27 })
    );
    // A comma before a closing parenthesis leaves a parameter missing.
    assert_eq!(
        StepParser::parse(b"ISO-10303-21;\nDATA;\n#1 = POINT(1,);"),
        Err(CadError::Unexpected { offset: 33 })
    );
    let deep = format!(
        "ISO-10303-21;DATA;#1=A({}{});ENDSEC;END-ISO-10303-21;",
        "(".repeat(300),
        ")".repeat(300)
    );
    assert!(matches!(
        StepParser::parse(deep.as_bytes()),
        Err(CadError::Unexpected { .. })
    ));
}

#[test]
fn schemas_are_known_by_name() {
    assert_eq!(
        StepSchema::from_schema_name("CONFIG_CONTROL_DESIGN"),
        Some(StepSchema::Ap203)
    );
    assert_eq!(
        StepSchema::from_schema_name(
            "AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF { 1 0 10303 442 1 1 4 }"
        ),
        Some(StepSchema::Ap242)
    );
    assert_eq!(
        StepSchema::from_schema_name("ifc2x3"),
        Some(StepSchema::Ifc2x3)
    );
    assert_eq!(
        StepSchema::from_schema_name("IFC4X3_ADD2"),
        Some(StepSchema::Ifc4x3)
    );
    assert_eq!(StepSchema::from_schema_name("IFC4"), Some(StepSchema::Ifc4));
    assert_eq!(
        StepSchema::from_schema_name("AUTOMOTIVE_DESIGN_CC2 { 1 2 10303 214 -1 1 5 4 }"),
        Some(StepSchema::Ap214)
    );
    assert_eq!(StepSchema::from_schema_name("SOMETHING_ELSE"), None);
}

/// An IGES line: 72 data columns, the section letter, and the sequence number.
fn iges_line(data: &str, letter: char, sequence: u32) -> String {
    format!("{data:<72}{letter}{sequence:>7}\n")
}

fn iges(directory_pointer: u32, terminate_d: u32) -> String {
    let mut file = String::new();
    file += &iges_line("A line, written by hand.", 'S', 1);
    file += &iges_line(
        "1H,,1H;,4HPART,8HPART.IGS,4Huast,4Huast,32,38,6,308,15,4HPART,1.,2,2HMM,",
        'G',
        1,
    );
    file += &iges_line(
        "1,0.5,15H20261109.120000,1.E-3,100.,3HAda,4HUAST,11,0,",
        'G',
        2,
    );
    file += &iges_line("15H20261109.120000;", 'G', 3);
    file += &iges_line(
        &format!(
            "     110{directory_pointer:>8}{}00000000",
            "       0".repeat(6)
        ),
        'D',
        1,
    );
    file += &iges_line(
        "     110       0       0       1       0                LINE       1",
        'D',
        2,
    );
    file += &iges_line(&format!("{:<64}{:>8}", "110,0.,0.,0.,1.,1.,0.;", 1), 'P', 1);
    file += &iges_line(
        &format!("S{:>7}G{:>7}D{:>7}P{:>7}", 1, 3, terminate_d, 1),
        'T',
        1,
    );
    file
}

#[test]
fn iges_sections_and_global_parameters_are_read() {
    let source = iges(1, 2);
    let document = IgesParser::parse(source.as_bytes()).unwrap();
    let tree = &document.tree;
    assert_lossless(source.as_bytes(), tree);
    assert_eq!(document.issues, []);
    assert_eq!(
        tree.node(tree.root()).attribute("language"),
        Some(&AttributeValue::Text("code:iges@5.3".into()))
    );
    assert_eq!(document.start, ["A line, written by hand."]);
    let global = &document.global;
    assert_eq!(global.file_name.as_deref(), Some("PART.IGS"));
    assert_eq!(global.unit_name.as_deref(), Some("MM"));
    assert_eq!(
        global
            .unit
            .as_ref()
            .and_then(|u| u.to_ucum().ok())
            .as_deref(),
        Some("mm")
    );
    assert_eq!(global.version, Some(IgesVersion::V5_3));
    assert_eq!(
        global.model_scale.map(|d| d.to_string()).as_deref(),
        Some("1")
    );
    assert_eq!(
        global.resolution.map(|d| d.to_string()).as_deref(),
        Some("0.001")
    );
    assert_eq!(global.author.as_deref(), Some("Ada"));
    assert_eq!(global.organization.as_deref(), Some("UAST"));

    assert_eq!(document.entries.len(), 1);
    let entry = &document.entries[0];
    assert_eq!(
        (
            entry.entity_type,
            entry.form,
            entry.parameter,
            entry.parameter_lines
        ),
        (110, 0, 1, 1)
    );
    assert_eq!(entry.label.as_deref(), Some("LINE"));
    assert_eq!(
        tree.node(entry.node).attribute("pointer_ok"),
        Some(&AttributeValue::Flag(true))
    );
    assert_eq!(kinds(tree, CadNode::Line).len(), 8);
    let keywords: Vec<_> = kinds(tree, CadNode::Section)
        .into_iter()
        .map(|id| text(tree, id, "keyword").unwrap().to_string())
        .collect();
    assert_eq!(keywords, ["S", "G", "D", "P", "T"]);
}

#[test]
fn broken_iges_rules_are_issues() {
    let source = iges(2, 4);
    let document = IgesParser::parse(source.as_bytes()).unwrap();
    assert_lossless(source.as_bytes(), &document.tree);
    let d = source.find("     110").unwrap() as u64;
    let t = source.rfind("S      1G").unwrap() as u64;
    assert_eq!(
        document.issues,
        [
            CadIssue::BadPointer {
                offset: d,
                sequence: 1
            },
            CadIssue::CountMismatch {
                offset: t + 16,
                section: IgesSection::Directory,
                declared: 4,
                found: 2
            },
        ]
    );
    assert_eq!(
        document
            .tree
            .node(document.entries[0].node)
            .attribute("pointer_ok"),
        Some(&AttributeValue::Flag(false))
    );

    // A line out of order and a gap in the numbering.
    let mut lines: Vec<String> = iges(1, 2).lines().map(|l| format!("{l}\n")).collect();
    lines.swap(0, 1);
    lines[5] = lines[5].replace("D      2", "D      3");
    let source: String = lines.concat();
    let document = IgesParser::parse(source.as_bytes()).unwrap();
    assert_lossless(source.as_bytes(), &document.tree);
    assert!(
        document
            .issues
            .contains(&CadIssue::SectionOrder { offset: 81 })
    );
    assert!(document.issues.iter().any(|issue| matches!(
        issue,
        CadIssue::SequenceGap {
            section: IgesSection::Directory,
            expected: 2,
            found: 3,
            ..
        }
    )));
}

#[test]
fn iges_gaps_count_lines_and_keep_pointers() {
    // The parameter line is numbered 3, and the entry points at 3: the
    // pointer resolves by number, and the terminate count is still one line.
    let source = iges(3, 2).replace(&format!("{:>8}P      1", 1), &format!("{:>8}P      3", 1));
    let document = IgesParser::parse(source.as_bytes()).unwrap();
    assert_lossless(source.as_bytes(), &document.tree);
    assert_eq!(
        document.issues,
        [CadIssue::SequenceGap {
            offset: source.find("P      3").unwrap() as u64 + 1,
            section: IgesSection::Parameter,
            expected: 1,
            found: 3
        }]
    );
    assert_eq!(
        document
            .tree
            .node(document.entries[0].node)
            .attribute("pointer_ok"),
        Some(&AttributeValue::Flag(true))
    );
}

#[test]
fn iges_without_global_or_terminate_sections_is_reported() {
    let lines: Vec<String> = iges(1, 2).lines().map(|l| format!("{l}\n")).collect();
    let source: String = [&lines[0..1], &lines[4..7]].concat().concat();
    let document = IgesParser::parse(source.as_bytes()).unwrap();
    assert_lossless(source.as_bytes(), &document.tree);
    assert_eq!(
        document.issues,
        [
            CadIssue::MissingSection {
                offset: 81,
                section: IgesSection::Global
            },
            CadIssue::MissingSection {
                offset: source.len() as u64,
                section: IgesSection::Terminate
            },
        ]
    );
}

#[test]
fn iges_without_line_ends_is_split_into_records() {
    let source = iges(1, 2).replace('\n', "");
    let document = IgesParser::parse(source.as_bytes()).unwrap();
    assert_lossless(source.as_bytes(), &document.tree);
    assert_eq!(document.issues, []);
    assert_eq!(document.entries.len(), 1);
}

#[test]
fn unreadable_iges_is_an_error() {
    assert_eq!(IgesParser::parse(b""), Err(CadError::NotIges));
    assert_eq!(IgesParser::parse(b"ISO-10303-21;"), Err(CadError::NotIges));
    let compressed = format!("{:<72}C{:>7}\n", "", 1);
    assert_eq!(
        IgesParser::parse(compressed.as_bytes()),
        Err(CadError::UnsupportedIges { offset: 72 })
    );
}

/// Reads every file in the folder an environment variable names, and
/// requires each to read losslessly with no issues.
fn reads_fixtures<D>(
    variable: &str,
    parse: fn(&[u8]) -> Result<D, CadError>,
    describe: fn(&D) -> (String, &Tree, &[CadIssue]),
) {
    let folder = std::env::var(variable).unwrap_or_else(|_| panic!("{variable} is set"));
    let mut paths: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    paths.sort();
    assert!(!paths.is_empty());
    let mut failures = Vec::new();
    for path in paths {
        let source = std::fs::read(&path).unwrap();
        let document = parse(&source).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let (summary, tree, issues) = describe(&document);
        assert_lossless(&source, tree);
        if !issues.is_empty() {
            failures.push(format!(
                "{}: {:?}",
                path.display(),
                &issues[..issues.len().min(5)]
            ));
        }
        eprintln!("{}: {summary}", path.display());
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
#[ignore = "needs a folder of STEP files named by UAST_STEP_FIXTURES"]
fn reads_step_files_other_tools_wrote() {
    reads_fixtures("UAST_STEP_FIXTURES", StepParser::parse, |document| {
        let language = document
            .tree
            .node(document.tree.root())
            .attribute("language")
            .and_then(AttributeValue::as_text)
            .unwrap_or_default()
            .to_string();
        (
            format!("{language}, {} instances", document.instances.len()),
            &document.tree,
            &document.issues,
        )
    });
}

#[test]
#[ignore = "needs a folder of IGES files named by UAST_IGES_FIXTURES"]
fn reads_iges_files_other_tools_wrote() {
    reads_fixtures("UAST_IGES_FIXTURES", IgesParser::parse, |document| {
        let language = document
            .tree
            .node(document.tree.root())
            .attribute("language")
            .and_then(AttributeValue::as_text)
            .unwrap_or_default()
            .to_string();
        (
            format!(
                "{language}, {} entries, unit {:?}",
                document.entries.len(),
                document.global.unit_name
            ),
            &document.tree,
            &document.issues,
        )
    });
}
