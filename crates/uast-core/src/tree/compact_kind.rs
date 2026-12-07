use super::{AttributeKey, AttributeName, AttributeValue, NodeType};

/// One entry of a [`CompactTree`](super::CompactTree)'s kind table: a node
/// type and the attributes every node of this kind carries.
///
/// Nodes reference a kind by index, so an attribute such as a grammar's
/// `syntax_kind` is written once per distinct kind rather than once per node.
/// `syntax_field` is the one attribute held per node instead, because the same
/// kind appears under many fields.
///
/// An attribute whose value is exactly the node's own source text (an
/// identifier, a keyword's spelling) is listed by key in `source_text` rather
/// than stored, since the source and the node's span recover it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CompactKind {
    pub node_type: NodeType,
    pub attributes: Vec<(String, AttributeValue)>,
    pub source_text: Vec<String>,
}

impl CompactKind {
    /// The stored attribute `key`, when this kind carries it. Keys listed in
    /// [`source_text`](Self::source_text) are not stored; use
    /// [`CompactTree::attribute`](super::CompactTree::attribute) to recover
    /// them from the source.
    pub fn attribute(&self, key: impl AttributeName) -> Option<&AttributeValue> {
        let key = key.attribute_name();
        self.attributes
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
    }

    /// The grammar's own name for the node, when the tree came from a parser
    /// that records one (`syntax_kind`, as the tree-sitter bridge does).
    pub fn syntax_kind(&self) -> Option<&str> {
        self.attribute(AttributeKey::SyntaxKind)
            .and_then(AttributeValue::as_text)
    }
}
