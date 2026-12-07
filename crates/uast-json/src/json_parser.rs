use serde::{Deserialize, Serialize};
use uast_core::{AttributeKey, AttributeValue, NodeType, SourceLanguage, Span, TreeBuilder, Uast};

use crate::JsonError;
use crate::json_reader::Reader;

/// A reader for JSON, emitting the core data node types of spec 0001 §5.2.
///
/// The dialect is the core one: `Object`, `Member`, `Array`, `String`, `Number`,
/// `Boolean` and `Null` are core types, and the registry reserves dialect 4 for
/// exactly this body. Every node carries the byte span of the text it came from,
/// so a leaf's value is read from the source and not from an attribute — the
/// opposite of a binary container, where there is no source to point at.
///
/// The span holds the literal *as written*: escape sequences are checked against
/// the grammar but not decoded. A caller comparing member keys must decode both
/// sides, because `"a"` and `"\u0061"` are one key written two ways.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct JsonParser;

impl JsonParser {
    /// Reads one JSON document into a tree.
    pub fn parse(source: &str) -> Result<Uast, JsonError> {
        let mut reader = Reader {
            bytes: source.as_bytes(),
            offset: 0,
            builder: TreeBuilder::new(),
        };

        reader.skip_whitespace();
        let body = reader.value(0)?;
        reader.skip_whitespace();
        if reader.offset < reader.bytes.len() {
            return Err(JsonError::TrailingContent {
                offset: reader.offset,
            });
        }

        let root = reader.builder.push(
            NodeType::ROOT,
            Span::new(0, source.len() as u64).unwrap_or(Span::EMPTY),
            vec![(
                AttributeKey::Language.into(),
                AttributeValue::Text(SourceLanguage::JSON.to_string()),
            )],
            &[body],
        )?;

        reader
            .builder
            .finish(root)
            .map(Uast::Tree)
            .map_err(JsonError::Tree)
    }
}

#[cfg(test)]
mod tests {
    use super::JsonParser;
    use crate::JsonError;
    use uast_core::{AttributeValue, NodeId, NodeType, Tree, Uast};

    fn tree_of(source: &str) -> Tree {
        match JsonParser::parse(source).expect("the document parses") {
            Uast::Tree(tree) => tree,
            other => panic!("expected a spine tree, got {other:?}"),
        }
    }

    /// The text a node spans, which is the whole point of a text dialect.
    fn slice<'a>(source: &'a str, tree: &Tree, id: NodeId) -> &'a str {
        let span = tree.node(id).span;
        &source[span.start as usize..span.end as usize]
    }

    /// The value of the member named `key` in an object node.
    fn member(source: &str, tree: &Tree, object: NodeId, key: &str) -> Option<NodeId> {
        let wanted = format!("\"{key}\"");
        tree.node(object)
            .children
            .iter()
            .find(|member| slice(source, tree, tree.node(**member).children[0]) == wanted)
            .map(|member| tree.node(*member).children[1])
    }

    #[test]
    fn a_document_becomes_the_core_data_nodes() {
        let source =
            r#"{"a": 1, "b": -2.5e3, "c": "x", "d": true, "e": null, "f": [1, 2], "g": {}}"#;
        let tree = tree_of(source);

        let root = tree.node(tree.root());
        assert_eq!(root.node_type, NodeType::ROOT);
        assert_eq!(
            root.attribute(uast_core::AttributeKey::Language),
            Some(&AttributeValue::Text("code:json".to_string()))
        );

        let object = tree.body().expect("a root has one body");
        assert_eq!(tree.node(object).node_type, NodeType::OBJECT);
        assert_eq!(tree.node(object).children.len(), 7);

        let a = member(source, &tree, object, "a").expect("the member a");
        assert_eq!(tree.node(a).node_type, NodeType::NUMBER);
        assert_eq!(slice(source, &tree, a), "1");

        let b = member(source, &tree, object, "b").expect("the member b");
        assert_eq!(tree.node(b).node_type, NodeType::NUMBER);
        assert_eq!(slice(source, &tree, b), "-2.5e3");

        let c = member(source, &tree, object, "c").expect("the member c");
        assert_eq!(tree.node(c).node_type, NodeType::STRING);
        assert_eq!(slice(source, &tree, c), "\"x\"");

        let d = member(source, &tree, object, "d").expect("the member d");
        assert_eq!(tree.node(d).node_type, NodeType::BOOLEAN);
        assert_eq!(
            tree.node(d).attribute("value"),
            Some(&AttributeValue::Flag(true))
        );

        let e = member(source, &tree, object, "e").expect("the member e");
        assert_eq!(tree.node(e).node_type, NodeType::NULL);
        assert_eq!(slice(source, &tree, e), "null");

        let f = member(source, &tree, object, "f").expect("the member f");
        assert_eq!(tree.node(f).node_type, NodeType::ARRAY);
        assert_eq!(tree.node(f).children.len(), 2);

        let g = member(source, &tree, object, "g").expect("the member g");
        assert_eq!(tree.node(g).node_type, NodeType::OBJECT);
        assert!(tree.node(g).children.is_empty());
    }

    #[test]
    fn a_member_spans_its_key_through_its_value() {
        let source = "{\"k\": [1]}";
        let tree = tree_of(source);
        let object = tree.body().expect("a body");
        let member = tree.node(object).children[0];

        assert_eq!(tree.node(member).node_type, NodeType::MEMBER);
        assert_eq!(tree.node(member).children.len(), 2);
        assert_eq!(slice(source, &tree, member), "\"k\": [1]");
    }

    #[test]
    fn escapes_are_checked_but_not_decoded() {
        let source = r#"{"k": "a\"b\u00e9\n"}"#;
        let tree = tree_of(source);
        let object = tree.body().expect("a body");
        let value = member(source, &tree, object, "k").expect("the member");
        // The literal is the text; a caller reads the value through the span.
        assert_eq!(slice(source, &tree, value), r#""a\"b\u00e9\n""#);
    }

    #[test]
    fn nesting_is_bounded_rather_than_unbounded() {
        let deep = format!("{}{}", "[".repeat(130), "]".repeat(130));
        assert_eq!(
            JsonParser::parse(&deep),
            Err(JsonError::DepthLimit { depth: 128 })
        );

        let shallow = format!("{}{}", "[".repeat(100), "]".repeat(100));
        assert!(JsonParser::parse(&shallow).is_ok());
    }

    #[test]
    fn malformed_documents_are_refused_with_their_offset() {
        assert_eq!(
            JsonParser::parse("{\"a\": 1,}"),
            Err(JsonError::TrailingComma { offset: 8 })
        );
        assert_eq!(
            JsonParser::parse("[1,]"),
            Err(JsonError::TrailingComma { offset: 3 })
        );
        assert_eq!(
            JsonParser::parse("1 2"),
            Err(JsonError::TrailingContent { offset: 2 })
        );
        assert_eq!(
            JsonParser::parse("\"a\\qb\""),
            Err(JsonError::InvalidEscape { offset: 2 })
        );
        assert_eq!(
            JsonParser::parse("\"a\u{1}b\""),
            Err(JsonError::ControlInString { offset: 2 })
        );
        assert_eq!(
            JsonParser::parse("01"),
            Err(JsonError::TrailingContent { offset: 1 })
        );
        assert_eq!(
            JsonParser::parse("-"),
            Err(JsonError::InvalidNumber { offset: 0 })
        );
        assert_eq!(
            JsonParser::parse("1."),
            Err(JsonError::InvalidNumber { offset: 0 })
        );
        assert_eq!(
            JsonParser::parse("tru"),
            Err(JsonError::UnexpectedByte {
                offset: 0,
                byte: b't'
            })
        );
        assert_eq!(JsonParser::parse(""), Err(JsonError::UnexpectedEnd));
        assert_eq!(JsonParser::parse("{\"a\""), Err(JsonError::UnexpectedEnd));
    }

    #[test]
    fn a_checkpoint_config_is_one_tree() {
        let path = "/tank/share/models/DS41-mini/config.json";
        let Ok(source) = std::fs::read_to_string(path) else {
            return;
        };
        let tree = tree_of(&source);

        let root = tree.body().expect("a body");
        assert_eq!(tree.node(root).node_type, NodeType::OBJECT);

        // The architecture is stated in the file, so the tree should say it.
        let text_config = member(&source, &tree, root, "text_config").expect("text_config");
        assert_eq!(tree.node(text_config).node_type, NodeType::OBJECT);
        let hidden = member(&source, &tree, text_config, "hidden_size").expect("hidden_size");
        assert_eq!(slice(&source, &tree, hidden), "5120");

        // A float keeps its literal, and a null is a value of its own.
        let eps = member(&source, &tree, text_config, "rms_norm_eps").expect("rms_norm_eps");
        assert_eq!(slice(&source, &tree, eps), "1e-20");
        let vision = member(&source, &tree, root, "vision_config").expect("vision_config");
        let ratio = member(&source, &tree, vision, "max_wh_ratio").expect("max_wh_ratio");
        assert_eq!(tree.node(ratio).node_type, NodeType::NULL);
    }

    #[test]
    #[ignore = "reads the checkpoints under /tank/share/models"]
    fn a_tokenizer_file_is_one_tree() {
        let path = "/tank/share/models/tokenizer.json";
        let Ok(source) = std::fs::read_to_string(path) else {
            return;
        };
        let tree = tree_of(&source);

        let root = tree.body().expect("a body");
        let model = member(&source, &tree, root, "model").expect("model");
        let vocab = member(&source, &tree, model, "vocab").expect("vocab");
        assert_eq!(tree.node(vocab).node_type, NodeType::OBJECT);
        assert_eq!(tree.node(vocab).children.len(), 128_000);

        let added = member(&source, &tree, root, "added_tokens").expect("added_tokens");
        assert_eq!(tree.node(added).node_type, NodeType::ARRAY);
        assert_eq!(tree.node(added).children.len(), 1_283);
    }
}
