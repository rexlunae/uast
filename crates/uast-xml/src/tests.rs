//! Behaviour of the XML reader and the document view.

use uast_core::{AttributeValue, NodeId, NodeType, Tree, XmlNode};

use crate::{XmlDocument, XmlError, XmlParser};

/// Concatenates every token's text in pre-order: the document again, if the
/// tree is lossless (spec 0001 INV-2).
fn tokens(source: &str, tree: &Tree) -> String {
    tree.pre_order_ids()
        .into_iter()
        .filter(|&id| tree.node(id).node_type == NodeType::TOKEN)
        .map(|id| {
            let span = tree.node(id).span;
            &source[span.start as usize..span.end as usize]
        })
        .collect()
}

fn kinds(document: &XmlDocument<'_>, kind: XmlNode) -> Vec<NodeId> {
    document
        .tree()
        .pre_order_ids()
        .into_iter()
        .filter(|&id| document.kind(id) == Some(kind))
        .collect()
}

const MATHML: &str = "\u{FEFF}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n\
<!DOCTYPE math [\n  <!ENTITY times \"&#xD7;\">\n  <!ENTITY % param \"ignored\">\n  <!ENTITY area \"a&times;b\">\n]>\n\
<!-- a formula -->\n\
<math xmlns=\"http://www.w3.org/1998/Math/MathML\" xmlns:x=\"urn:example\" display='block'>\r\n\
  <mi x:role=\"var\" title=\"a\tb&#10;c\">x</mi><mo>&lt;</mo><mn>2</mn>\n\
  <mtext>&area; &InvisibleTimes; ok</mtext>\n\
  <annotation encoding=\"text\"><![CDATA[x < 2 && y]]></annotation>\n\
  <?render fast?>\n\
  <none/>\n\
</math>\n\
<!-- after -->\n";

#[test]
fn every_byte_is_in_one_token() {
    let tree = XmlParser::parse_tree(MATHML).unwrap();
    assert_eq!(tokens(MATHML, &tree), MATHML);
    tree.check().unwrap();
    assert_eq!(
        tree.node(tree.root()).attribute("language"),
        Some(&AttributeValue::Text("code:xml".to_string()))
    );
}

#[test]
fn names_and_namespaces_are_resolved() {
    let document = XmlParser::read(MATHML).unwrap();
    let math = document.root_element();
    let mathml = Some("http://www.w3.org/1998/Math/MathML");
    assert!(document.is(math, mathml, "math"));
    assert_eq!(
        document.attribute_value(math, "display").as_deref(),
        Some("block")
    );

    let children = document.child_elements(math);
    let names: Vec<_> = children
        .iter()
        .map(|&id| document.name(id).unwrap())
        .collect();
    assert_eq!(names, ["mi", "mo", "mn", "mtext", "annotation", "none"]);
    // The default namespace reaches every descendant.
    assert!(
        children
            .iter()
            .all(|&child| document.namespace(child) == mathml)
    );

    let mi = children[0];
    let role = document.attribute(mi, Some("urn:example"), "role").unwrap();
    assert_eq!(document.name(role), Some("x:role"));
    assert_eq!(document.local_name(role), Some("role"));
    assert_eq!(document.value(role), "var");
    // An unprefixed attribute is in no namespace, whatever the default.
    let title = document.attribute(mi, None, "title").unwrap();
    assert_eq!(document.namespace(title), None);
    // A literal tab becomes a space; a character reference to a newline stays.
    assert_eq!(document.value(title), "a b\nc");
    assert_eq!(document.text(mi), "x");
    assert_eq!(document.text(children[1]), "<");
    assert_eq!(document.slice(children[1]), "<mo>&lt;</mo>");
}

#[test]
fn entities_decode_and_unknown_ones_are_marked() {
    let document = XmlParser::read(MATHML).unwrap();
    let mtext = document.child_elements(document.root_element())[3];
    // `&area;` expands through `&times;` to `a×b`; `&InvisibleTimes;` is a
    // MathML entity no DTD here declares.
    assert_eq!(document.text(mtext), "a×b  ok");
    let text = document.tree().node(mtext).children[1];
    assert_eq!(
        document.tree().node(text).attribute("complete"),
        Some(&AttributeValue::Flag(false))
    );
    let references = kinds(&document, XmlNode::Reference);
    let unknown = references
        .iter()
        .find(|&&id| document.slice(id) == "&InvisibleTimes;")
        .unwrap();
    assert_eq!(document.tree().node(*unknown).attribute("value"), None);
    let known = references
        .iter()
        .find(|&&id| document.slice(id) == "&area;")
        .unwrap();
    assert_eq!(document.value(*known), "a×b");
}

#[test]
fn every_construct_is_a_node_with_its_span() {
    let document = XmlParser::read(MATHML).unwrap();
    let only = |kind| {
        let found = kinds(&document, kind);
        found
            .iter()
            .map(|&id| document.slice(id))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        only(XmlNode::Declaration),
        ["<?xml version=\"1.0\" encoding=\"UTF-8\"?>"]
    );
    assert!(only(XmlNode::Doctype)[0].starts_with("<!DOCTYPE math ["));
    assert_eq!(
        only(XmlNode::Comment),
        ["<!-- a formula -->", "<!-- after -->"]
    );
    assert_eq!(only(XmlNode::ProcessingInstruction), ["<?render fast?>"]);
    assert_eq!(only(XmlNode::CData), ["<![CDATA[x < 2 && y]]>"]);
    assert_eq!(only(XmlNode::EmptyTag), ["<none/>"]);
    assert_eq!(only(XmlNode::EndTag).last(), Some(&"</math>"));
    let cdata = kinds(&document, XmlNode::CData)[0];
    assert_eq!(document.value(cdata), "x < 2 && y");
    let annotation = document.child_elements(document.root_element())[4];
    assert_eq!(document.text(annotation), "x < 2 && y");
}

#[test]
fn malformed_documents_are_refused_where_they_fail() {
    let cases: &[(&str, XmlError)] = &[
        ("<a></b>", XmlError::MismatchedTag { offset: 5 }),
        (
            "<a x='1' x='2'/>",
            XmlError::DuplicateAttribute { offset: 9 },
        ),
        (
            "<a xmlns:p='u' xmlns:q='u' p:x='1' q:x='2'/>",
            XmlError::DuplicateAttribute { offset: 35 },
        ),
        ("<p:a/>", XmlError::UndeclaredPrefix { offset: 1 }),
        (
            "<a x='<'/>",
            XmlError::Syntax {
                offset: 6,
                expected: "no `<` inside an attribute value",
            },
        ),
        (
            "<a>]]></a>",
            XmlError::Syntax {
                offset: 3,
                expected: "no `]]>` in character data",
            },
        ),
        (
            "<a>&#0;</a>",
            XmlError::InvalidCharacterReference { offset: 3 },
        ),
        ("<a>\u{1}</a>", XmlError::IllegalCharacter { offset: 3 }),
        ("<!-- only -->", XmlError::MissingRoot),
        (
            "<a/>text",
            XmlError::Syntax {
                offset: 4,
                expected: "only comments, processing instructions and whitespace after the root",
            },
        ),
        (
            "<a/><b/>",
            XmlError::Syntax {
                offset: 4,
                expected: "only comments, processing instructions and whitespace after the root",
            },
        ),
        (
            "<!-- a -- b --><a/>",
            XmlError::Syntax {
                offset: 7,
                expected: "no `--` inside a comment",
            },
        ),
        (
            "<a>",
            XmlError::UnexpectedEnd {
                expected: "an end tag",
            },
        ),
        (
            "<a x=1/>",
            XmlError::Syntax {
                offset: 5,
                expected: "a quoted attribute value",
            },
        ),
        (
            "<a xmlns:p=''><p:b/></a>",
            XmlError::UndeclaredPrefix { offset: 15 },
        ),
    ];
    for (source, expected) in cases {
        assert_eq!(
            XmlParser::parse_tree(source).unwrap_err(),
            *expected,
            "{source}"
        );
    }
}

#[test]
fn the_default_namespace_can_be_undeclared() {
    let source = "<a xmlns='urn:a'><b xmlns=''><c/></b></a>";
    let document = XmlParser::read(source).unwrap();
    let a = document.root_element();
    let b = document.child_elements(a)[0];
    let c = document.child_elements(b)[0];
    assert_eq!(document.namespace(a), Some("urn:a"));
    assert_eq!(document.namespace(b), None);
    assert_eq!(document.namespace(c), None);
    let lang = XmlParser::read("<a xml:lang='en'/>").unwrap();
    let attribute = lang.attributes(lang.root_element())[0];
    assert_eq!(
        lang.namespace(attribute),
        Some("http://www.w3.org/XML/1998/namespace")
    );
}

#[test]
fn nesting_and_expansion_are_bounded() {
    let deep = format!("{}{}", "<a>".repeat(300), "</a>".repeat(300));
    assert_eq!(
        XmlParser::parse_tree(&deep).unwrap_err(),
        XmlError::DepthLimit { depth: 256 }
    );
    let shallow = format!("{}{}", "<a>".repeat(200), "</a>".repeat(200));
    assert!(XmlParser::parse_tree(&shallow).is_ok());

    let mut laughs = String::from("<!DOCTYPE a [<!ENTITY l0 \"lol\">");
    for level in 1..10 {
        let previous = format!("&l{};", level - 1);
        laughs.push_str(&format!("<!ENTITY l{level} \"{}\">", previous.repeat(10)));
    }
    laughs.push_str("]><a>&l9;</a>");
    assert!(matches!(
        XmlParser::parse_tree(&laughs),
        Err(XmlError::EntityExpansion { .. })
    ));
}

#[test]
fn whitespace_and_line_ends_are_kept_in_tokens_and_normalized_in_values() {
    let source = "<a>one\r\ntwo\rthree</a>";
    let document = XmlParser::read(source).unwrap();
    assert_eq!(document.text(document.root_element()), "one\ntwo\nthree");
    assert_eq!(tokens(source, document.tree()), source);
    let empty = XmlParser::read("<a x=''></a>").unwrap();
    let attribute = empty.attributes(empty.root_element())[0];
    assert_eq!(empty.value(attribute), "");
}

#[test]
#[ignore = "reads the XML files installed under /usr/share"]
fn installed_documents_read_back_byte_for_byte() {
    fn walk(dir: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, found);
            } else if matches!(
                path.extension().and_then(|e| e.to_str()),
                Some("xml" | "svg" | "xsd" | "xsl")
            ) {
                found.push(path);
            }
        }
    }
    let mut files = Vec::new();
    walk(std::path::Path::new("/usr/share"), &mut files);
    let (mut read, mut refused) = (0, Vec::new());
    for path in files.iter().take(3000) {
        let Ok(source) = std::fs::read_to_string(path) else {
            continue;
        };
        match XmlParser::parse_tree(&source) {
            Ok(tree) => {
                assert_eq!(tokens(&source, &tree), source, "{}", path.display());
                read += 1;
            }
            Err(error) => refused.push(format!("{}: {error}", path.display())),
        }
    }
    eprintln!("read {read}, refused {}", refused.len());
    for line in refused.iter().take(20) {
        eprintln!("{line}");
    }
}

fn attribute_of_root(source: &str, name: &str) -> Option<String> {
    let document = XmlParser::read(source).unwrap();
    let root = document.root_element();
    document
        .attribute_value(root, name)
        .map(|value| value.to_string())
}

#[test]
fn an_entity_in_an_attribute_is_normalized_like_the_attribute() {
    // A character reference in an entity's value is expanded where the entity
    // is declared, so its tab is replacement text and becomes a space where the
    // entity is used in an attribute (XML 1.0 §3.3.3) — as a literal tab does.
    for value in ["a\tb", "a&#9;b", "a\r\nb"] {
        let source = format!("<!DOCTYPE a [<!ENTITY e '{value}'>]><a x='&e;'/>");
        assert_eq!(
            attribute_of_root(&source, "x").as_deref(),
            Some("a b"),
            "{value}"
        );
    }
    // A reference that survives into the replacement text, `&#38;#9;` read as
    // `&#9;`, names its character where the entity is used, and that stays.
    let escaped = "<!DOCTYPE a [<!ENTITY e 'a&#38;#9;b'>]><a x='&e;'/>";
    assert_eq!(attribute_of_root(escaped, "x").as_deref(), Some("a\tb"));
    // In content the replacement text keeps its white space.
    let document = XmlParser::read("<!DOCTYPE a [<!ENTITY e 'a\tb'>]><a>&e;</a>").unwrap();
    assert_eq!(document.text(document.root_element()), "a\tb");
}

#[test]
fn an_entity_may_not_bring_a_less_than_sign_into_an_attribute() {
    assert!(matches!(
        XmlParser::parse_tree("<!DOCTYPE a [<!ENTITY e '<'>]><a x='&e;'/>"),
        Err(XmlError::Syntax { .. })
    ));
    // A character reference or the predefined entity is the way to write
    // one: `lt` stands for `&#60;`, so no literal `<` reaches the value.
    assert_eq!(
        attribute_of_root("<!DOCTYPE a [<!ENTITY e 'x&lt;y'>]><a x='&e;'/>", "x").as_deref(),
        Some("x<y")
    );
    assert_eq!(
        attribute_of_root(
            "<!DOCTYPE a [<!ENTITY e '&#38;#60;'>]><a x='&e;&lt;'/>",
            "x"
        )
        .as_deref(),
        Some("<<")
    );
    // In content the entity's text is kept as characters.
    assert!(XmlParser::parse_tree("<!DOCTYPE a [<!ENTITY e '<'>]><a>&e;</a>").is_ok());
}

#[test]
fn element_and_attribute_names_are_qualified_names() {
    for source in [
        "<p:x:y xmlns:p='urn:p'/>",
        "<p: xmlns:p='urn:p'/>",
        "<:x/>",
        "<a p:x:y='1' xmlns:p='urn:p'/>",
        "<a xmlns:='urn:p'/>",
    ] {
        assert!(
            matches!(XmlParser::parse_tree(source), Err(XmlError::Syntax { .. })),
            "{source}"
        );
    }
    assert!(XmlParser::parse_tree("<p:x xmlns:p='urn:p' p:y='1'/>").is_ok());
}

#[test]
fn reserved_prefixes_and_namespaces_cannot_be_rebound() {
    for source in [
        "<a xmlns:xml='urn:other' xml:lang='en'/>",
        "<a xmlns:xmlns='urn:other'/>",
        "<a xmlns:p='http://www.w3.org/XML/1998/namespace'/>",
        "<a xmlns:p='http://www.w3.org/2000/xmlns/'/>",
        "<a xmlns='http://www.w3.org/2000/xmlns/'/>",
        "<a xmlns='http://www.w3.org/XML/1998/namespace'/>",
    ] {
        assert!(
            matches!(
                XmlParser::parse_tree(source),
                Err(XmlError::ReservedNamespace { .. })
            ),
            "{source}"
        );
    }
    // Binding `xml` to its own namespace is allowed, if pointless.
    assert!(XmlParser::parse_tree("<a xmlns:xml='http://www.w3.org/XML/1998/namespace'/>").is_ok());
}

#[test]
fn an_external_entity_identifier_may_hold_a_greater_than_sign() {
    let source = "<!DOCTYPE a [<!ENTITY ext SYSTEM 'some>file'>\
                  <!ENTITY pub PUBLIC \"-//x>y//EN\" \"a>b.ent\"><!ENTITY e 'ok'>]><a>&e;</a>";
    let document = XmlParser::read(source).unwrap();
    assert_eq!(document.text(document.root_element()), "ok");
}

#[test]
fn the_xml_declaration_follows_its_grammar() {
    for good in [
        "<?xml version='1.0'?><a/>",
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><a/>",
        "<?xml version='1.0' encoding='ISO-8859-1' standalone='yes'?><a/>",
        "<?xml version='1.0' standalone='no'?><a/>",
    ] {
        assert!(XmlParser::parse_tree(good).is_ok(), "{good}");
    }
    for bad in [
        "<?xml version='1.1'?><a/>",
        "<?xml encoding='UTF-8' version='1.0'?><a/>",
        "<?xml version='1.0' version='1.0'?><a/>",
        "<?xml version='1.0' standalone='yes' encoding='UTF-8'?><a/>",
        "<?xml version='1.0' encoding='8bit'?><a/>",
        "<?xml version='1.0' standalone='maybe'?><a/>",
        "<?xml version='1.0' other='x'?><a/>",
        "<?xml encoding='UTF-8'?><a/>",
    ] {
        assert!(
            matches!(XmlParser::parse_tree(bad), Err(XmlError::Syntax { .. })),
            "{bad}"
        );
    }
}
