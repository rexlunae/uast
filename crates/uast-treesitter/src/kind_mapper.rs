//! The per-dialect half of the tree-sitter bridge.

use uast_core::{AttributeValue, NodeType};

/// Maps one tree-sitter node onto a spine node type and its attributes.
///
/// A dialect implements only this. Everything else — walking the CST,
/// converting the gaps tree-sitter omits into trivia, keeping spans byte-exact
/// — is done by the shared walker, so implementations cannot disagree about
/// structure or break the lossless invariant.
pub trait KindMapper {
    /// The spine type and attributes for a tree-sitter node whose source text
    /// is `source`.
    fn map(
        &self,
        node: tree_sitter::Node<'_>,
        source: &str,
    ) -> (NodeType, Vec<(String, AttributeValue)>);
}

/// The attributes for a keyword or punctuation leaf.
///
/// `kind` must be one of the spine's `TokenKind` values (`word`, `number`,
/// `symbol`, `whitespace`, `comment`, `other`). A keyword is a `word` there;
/// the exact spelling goes in `role` so a structure-only consumer can still
/// tell `def` from `return`. Devin review caught an earlier version writing
/// `keyword`, which `TokenKind::parse` rejects, leaving ordinary keywords
/// unclassifiable.
pub fn token_attributes(kind: &str) -> Vec<(String, AttributeValue)> {
    let class = if kind.chars().any(char::is_alphabetic) {
        "word"
    } else {
        "symbol"
    };
    vec![
        ("kind".to_string(), AttributeValue::Text(class.to_string())),
        ("role".to_string(), AttributeValue::Text(kind.to_string())),
    ]
}

/// A `Group` carrying the source node kind as its `role`.
pub fn group(kind: &str) -> (NodeType, Vec<(String, AttributeValue)>) {
    (
        NodeType::GROUP,
        vec![("role".to_string(), AttributeValue::Text(kind.to_string()))],
    )
}

/// A `Name` leaf holding an identifier's text.
pub fn name(text: String) -> (NodeType, Vec<(String, AttributeValue)>) {
    (
        NodeType::NAME,
        vec![("identifier".to_string(), AttributeValue::Text(text))],
    )
}

/// A `Literal` leaf of the given kind.
///
/// `kind` must be one of the spine's literal vocabulary: `string`, `number`,
/// `boolean` or `none` (spec 0001 §5.2). Anything else is not a literal kind a
/// consumer can interpret.
pub fn literal(kind: &str) -> (NodeType, Vec<(String, AttributeValue)>) {
    (
        NodeType::LITERAL,
        vec![("kind".to_string(), AttributeValue::Text(kind.to_string()))],
    )
}

/// A comment `Token` leaf.
pub fn comment() -> (NodeType, Vec<(String, AttributeValue)>) {
    (
        NodeType::TOKEN,
        vec![(
            "kind".to_string(),
            AttributeValue::Text("comment".to_string()),
        )],
    )
}
