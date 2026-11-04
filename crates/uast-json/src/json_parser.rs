use serde::{Deserialize, Serialize};
use uast_core::{AttributeValue, NodeId, NodeType, Span, TreeBuilder, Uast};

use crate::JsonError;

/// How deep containers may nest before the reader gives up.
///
/// The limit bounds the call stack, not the language: a checkpoint's
/// `config.json` nests five levels, and a document that nests hundreds is one
/// this reader refuses rather than overflows on.
const DEPTH_LIMIT: usize = 128;

/// A reader for JSON, emitting the core data node types of spec 0001 §5.2.
///
/// The dialect is the core one: `Object`, `Member`, `Array`, `String`, `Number`,
/// `Boolean` and `Null` are core types, and the registry reserves dialect 4 for
/// exactly this body. Every node carries the byte span of the text it came from,
/// so a leaf's value is read from the source and not from an attribute — the
/// opposite of a binary container, where there is no source to point at.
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
                "language".to_string(),
                AttributeValue::Text("json".to_string()),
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

/// A cursor over the source and the tree it is building.
struct Reader<'a> {
    bytes: &'a [u8],
    offset: usize,
    builder: TreeBuilder,
}

impl Reader<'_> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.offset).copied()
    }

    fn skip_whitespace(&mut self) {
        while let Some(byte) = self.peek() {
            if matches!(byte, b' ' | b'\t' | b'\n' | b'\r') {
                self.offset += 1;
            } else {
                break;
            }
        }
    }

    /// The span of the bytes consumed since `start`.
    fn span_from(&self, start: usize) -> Span {
        Span::new(start as u64, self.offset as u64).unwrap_or(Span::EMPTY)
    }

    /// One value, at the byte the cursor stands on.
    fn value(&mut self, depth: usize) -> Result<NodeId, JsonError> {
        match self.peek() {
            None => Err(JsonError::UnexpectedEnd),
            Some(b'{') => self.object(depth + 1),
            Some(b'[') => self.array(depth + 1),
            Some(b'"') => self.string(),
            Some(b't') | Some(b'f') => self.boolean(),
            Some(b'n') => self.null(),
            Some(b'-' | b'0'..=b'9') => self.number(),
            Some(byte) => Err(JsonError::UnexpectedByte {
                offset: self.offset,
                byte,
            }),
        }
    }

    fn object(&mut self, depth: usize) -> Result<NodeId, JsonError> {
        self.guard(depth)?;
        let start = self.offset;
        self.offset += 1; // '{'

        let mut members = Vec::new();
        self.skip_whitespace();
        if self.peek() == Some(b'}') {
            self.offset += 1;
            return self.pushed(NodeType::OBJECT, start, Vec::new());
        }

        loop {
            self.skip_whitespace();
            if self.peek() != Some(b'"') {
                return Err(self.unexpected());
            }
            let key_start = self.offset;
            let key = self.string()?;
            self.skip_whitespace();
            if self.peek() != Some(b':') {
                return Err(self.unexpected());
            }
            self.offset += 1; // ':'
            self.skip_whitespace();
            let value = self.value(depth)?;
            // A member spans its key through its value, so its text is the
            // member as it was written.
            members.push(self.builder.push(
                NodeType::MEMBER,
                self.span_from(key_start),
                Vec::new(),
                &[key, value],
            )?);

            self.skip_whitespace();
            match self.peek() {
                Some(b',') => {
                    self.offset += 1;
                    self.skip_whitespace();
                    if self.peek() == Some(b'}') {
                        return Err(JsonError::TrailingComma {
                            offset: self.offset,
                        });
                    }
                }
                Some(b'}') => {
                    self.offset += 1;
                    break;
                }
                None => return Err(JsonError::UnexpectedEnd),
                Some(_) => return Err(self.unexpected()),
            }
        }

        self.pushed(NodeType::OBJECT, start, members)
    }

    fn array(&mut self, depth: usize) -> Result<NodeId, JsonError> {
        self.guard(depth)?;
        let start = self.offset;
        self.offset += 1; // '['

        let mut elements = Vec::new();
        self.skip_whitespace();
        if self.peek() == Some(b']') {
            self.offset += 1;
            return self.pushed(NodeType::ARRAY, start, Vec::new());
        }

        loop {
            self.skip_whitespace();
            elements.push(self.value(depth)?);
            self.skip_whitespace();
            match self.peek() {
                Some(b',') => {
                    self.offset += 1;
                    self.skip_whitespace();
                    if self.peek() == Some(b']') {
                        return Err(JsonError::TrailingComma {
                            offset: self.offset,
                        });
                    }
                }
                Some(b']') => {
                    self.offset += 1;
                    break;
                }
                None => return Err(JsonError::UnexpectedEnd),
                Some(_) => return Err(self.unexpected()),
            }
        }

        self.pushed(NodeType::ARRAY, start, elements)
    }

    fn guard(&self, depth: usize) -> Result<(), JsonError> {
        if depth > DEPTH_LIMIT {
            return Err(JsonError::DepthLimit { depth: DEPTH_LIMIT });
        }
        Ok(())
    }

    /// The error for a byte that does not belong where the cursor stands.
    fn unexpected(&self) -> JsonError {
        match self.peek() {
            Some(byte) => JsonError::UnexpectedByte {
                offset: self.offset,
                byte,
            },
            None => JsonError::UnexpectedEnd,
        }
    }

    /// A leaf that starts at `start` and ends where the cursor now stands.
    fn pushed(
        &mut self,
        node_type: NodeType,
        start: usize,
        children: Vec<NodeId>,
    ) -> Result<NodeId, JsonError> {
        Ok(self
            .builder
            .push(node_type, self.span_from(start), Vec::new(), &children)?)
    }

    /// A string literal, including its quotes in the span.
    ///
    /// The escape sequences are checked against the grammar but not decoded:
    /// the bytes are all in the source, so the text of the leaf is the literal
    /// and a caller that wants the value decodes it from the span.
    fn string(&mut self) -> Result<NodeId, JsonError> {
        let start = self.offset;
        self.offset += 1; // the opening quote

        loop {
            let byte = match self.peek() {
                None => return Err(JsonError::UnexpectedEnd),
                Some(byte) => byte,
            };

            match byte {
                b'"' => {
                    self.offset += 1;
                    return self.pushed(NodeType::STRING, start, Vec::new());
                }
                b'\\' => {
                    let escape = self.offset;
                    self.offset += 1;
                    match self.peek() {
                        Some(b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't') => {
                            self.offset += 1;
                        }
                        Some(b'u') => {
                            self.offset += 1;
                            for _ in 0..4 {
                                match self.peek() {
                                    Some(digit) if digit.is_ascii_hexdigit() => self.offset += 1,
                                    _ => return Err(JsonError::InvalidEscape { offset: escape }),
                                }
                            }
                        }
                        _ => return Err(JsonError::InvalidEscape { offset: escape }),
                    }
                }
                byte if byte < 0x20 => {
                    return Err(JsonError::ControlInString {
                        offset: self.offset,
                    });
                }
                _ => self.offset += 1,
            }
        }
    }

    /// A number literal: `-`, an integer part, a fraction and an exponent, in
    /// that order and no other.
    fn number(&mut self) -> Result<NodeId, JsonError> {
        let start = self.offset;

        if self.peek() == Some(b'-') {
            self.offset += 1;
        }

        match self.peek() {
            Some(b'0') => self.offset += 1,
            Some(b'1'..=b'9') => {
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.offset += 1;
                }
            }
            _ => return Err(JsonError::InvalidNumber { offset: start }),
        }

        if self.peek() == Some(b'.') {
            self.offset += 1;
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(JsonError::InvalidNumber { offset: start });
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.offset += 1;
            }
        }

        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.offset += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.offset += 1;
            }
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err(JsonError::InvalidNumber { offset: start });
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.offset += 1;
            }
        }

        self.pushed(NodeType::NUMBER, start, Vec::new())
    }

    /// `true` or `false`. The boolean's value is an attribute, because it is one
    /// of the few leaves whose meaning is not in its spelling alone: `true` and
    /// `"true"` are different values with the same text.
    fn boolean(&mut self) -> Result<NodeId, JsonError> {
        let start = self.offset;
        let value = if self.consume(b"true") {
            true
        } else if self.consume(b"false") {
            false
        } else {
            return Err(self.unexpected());
        };

        Ok(self.builder.push_leaf(
            NodeType::BOOLEAN,
            self.span_from(start),
            vec![("value".to_string(), AttributeValue::Flag(value))],
        )?)
    }

    /// `null`.
    fn null(&mut self) -> Result<NodeId, JsonError> {
        let start = self.offset;
        if !self.consume(b"null") {
            return Err(self.unexpected());
        }
        self.pushed(NodeType::NULL, start, Vec::new())
    }

    /// Consumes `word` when the cursor stands on it.
    fn consume(&mut self, word: &[u8]) -> bool {
        if self.bytes[self.offset..].starts_with(word) {
            self.offset += word.len();
            true
        } else {
            false
        }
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
            root.attribute("language"),
            Some(&AttributeValue::Text("json".to_string()))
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
