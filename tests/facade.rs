//! A client reaches a dialect through the facade.
//!
//! These tests name types through `uast_grammar` alone, so a re-export that goes
//! missing is a compile error here rather than a second dependency downstream.

#[cfg(feature = "natural-language")]
#[test]
fn text_form_is_available_with_its_parser() {
    use uast_grammar::{DiscourseParser, LanguageTag, NodeType, TextForm};

    let language: LanguageTag = "en".parse().expect("a language tag");
    let tree =
        DiscourseParser::parse_form("One\nTwo", &language, TextForm::Verse).expect("verse parses");
    assert_eq!(
        tree.pre_order_ids()
            .into_iter()
            .filter(|&id| tree.node(id).node_type == NodeType::LINE)
            .count(),
        2
    );
}

#[cfg(feature = "gguf")]
#[test]
fn the_gguf_dialect_is_available_beside_its_parser() {
    use uast_grammar::{GgufNode, GgufParser, NodeType};

    // The kinds resolve through the facade, and a name finds the kind again.
    let node_type: NodeType = GgufNode::Model.node_type();
    assert_eq!(
        node_type,
        GgufNode::from_name("Model")
            .expect("a known name")
            .node_type()
    );

    // The parser that emits them is reached through the same crate.
    // A container is read from a stream, and a slice is one.
    assert_eq!(
        GgufParser::read(&b"NOPE"[..]),
        Err(uast_grammar::GgufError::NotGguf)
    );
}

#[cfg(feature = "json")]
#[test]
fn the_json_dialect_is_available_as_one_tree() {
    use uast_grammar::{JsonParser, NodeType, Uast};

    let Uast::Tree(tree) = JsonParser::parse(r#"{"a": [1, true]}"#).expect("a document") else {
        panic!("expected a spine tree");
    };

    let object = tree.body().expect("a body");
    assert_eq!(tree.node(object).node_type, NodeType::OBJECT);
}

#[cfg(feature = "pickle")]
#[test]
fn the_pickle_dialect_is_available_beside_its_reader_and_writer() {
    use uast_grammar::{PickleNode, PickleParser, PickleWriter, Uast};

    // pickle.dumps([1, 'a'], 2) in CPython.
    let data = b"\x80\x02]q\x00(K\x01X\x01\x00\x00\x00aq\x01e.";
    let Ok(Uast::Tree(tree)) = PickleParser::parse(data) else {
        panic!("the pickle reads");
    };
    let pickle = tree.body().expect("a body");
    assert_eq!(
        PickleNode::from_type(tree.node(pickle).node_type),
        Some(PickleNode::Pickle)
    );
    assert_eq!(PickleWriter::write(&tree, None).expect("it writes"), data);
}

#[cfg(feature = "safetensors")]
#[test]
fn the_safetensors_dialect_is_available_beside_its_parser() {
    use uast_grammar::{NodeType, SafetensorsDtype, SafetensorsNode, SafetensorsParser};

    let node_type: NodeType = SafetensorsNode::Tensor.node_type();
    assert_eq!(
        node_type,
        SafetensorsNode::from_name("Tensor")
            .expect("a known name")
            .node_type()
    );
    assert_eq!(SafetensorsDtype::from_name("BF16").name(), "BF16");

    // A container is read from a seekable stream, and a cursor is one.
    let empty = std::io::Cursor::new(&b""[..]);
    assert_eq!(
        SafetensorsParser::read(empty),
        Err(uast_grammar::SafetensorsError::Truncated)
    );
}

#[cfg(feature = "treesitter")]
#[test]
fn the_tree_sitter_bridge_reads_string_contents_through_the_facade() {
    use uast_grammar::{
        ContentParser, RustKindMapper, SourceLanguage, leaf_text, parse_with_contents,
    };

    // `treesitter` alone brings the reader `parse_with_contents` takes.
    let source = "fn main() { let q = \"SELECT id FROM users\"; }\n";
    let tree = parse_with_contents(
        uast_grammar::rust_language(),
        &SourceLanguage::RUST,
        &RustKindMapper,
        &ContentParser,
        source,
    )
    .expect("parses");
    assert_eq!(leaf_text(&tree, source), source);
    assert!(tree.pre_order_ids().into_iter().any(|id| {
        tree.node(id)
            .attribute("language")
            .and_then(|value| value.as_text())
            == Some("code:sql")
    }));
}

#[cfg(feature = "treesitter")]
#[test]
fn the_javascript_dialect_is_available_through_the_facade() {
    use uast_grammar::{LanguageBearing, SourceLanguage, Uast, parse_javascript};

    let source = "export function add(a, b) { return a + b; }\n";
    let Uast::Tree(tree) = parse_javascript(source).expect("a script parses") else {
        panic!("expected a spine tree");
    };
    tree.check().expect("well formed");
    assert_eq!(
        tree.source_language().expect("a language"),
        Some(SourceLanguage::JAVASCRIPT)
    );
    assert_eq!(uast_grammar::leaf_text(&tree, source), source);
}
