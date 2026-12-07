use serde::{Deserialize, Serialize};

use super::{
    AttributeKey, AttributeName, AttributeValue, GroupRole, LiteralKind, LoopKind, NodeId,
    NodeType, Span, TokenKind,
};

/// One node of the tree spine: a node type, a source span, ordered
/// attributes, ordered children, and the size of its subtree (spec 0001).
///
/// Trivia tokens (whitespace, comments) interleave with structural
/// children; token text is addressed through spans, never stored per node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Node {
    pub node_type: NodeType,
    pub span: Span,
    pub attributes: Vec<(String, AttributeValue)>,
    pub children: Vec<NodeId>,
    pub subtree_size: u32,
}

impl Node {
    /// Builds a leaf node with the given type, span, and attributes.
    pub fn leaf(
        node_type: NodeType,
        span: Span,
        attributes: Vec<(String, AttributeValue)>,
    ) -> Self {
        Self {
            node_type,
            span,
            attributes,
            children: Vec::new(),
            subtree_size: 1,
        }
    }

    /// Looks up an attribute by key: a core [`AttributeKey`], a dialect's
    /// own key type, or the key text. Keys are unique and sorted within a
    /// node (spec 0001 §5.3).
    pub fn attribute(&self, key: impl AttributeName) -> Option<&AttributeValue> {
        let key = key.attribute_name();
        self.attributes
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
    }

    /// The `kind` of a `Token` (spec 0001 §5.2), or `None` when this is not a
    /// token or its `kind` is not in the token vocabulary.
    pub fn token_kind(&self) -> Option<TokenKind> {
        self.kind_of(NodeType::TOKEN).and_then(TokenKind::parse)
    }

    /// The `kind` of a `Literal` (spec 0001 §5.2), or `None` when this is not
    /// a literal or its `kind` is absent or not in the literal vocabulary.
    pub fn literal_kind(&self) -> Option<LiteralKind> {
        self.kind_of(NodeType::LITERAL).and_then(LiteralKind::parse)
    }

    /// The `kind` of a `Loop` (spec 0001 §5.2), or `None` when this is not a
    /// loop or its `kind` is absent or not in the loop vocabulary.
    pub fn loop_kind(&self) -> Option<LoopKind> {
        self.kind_of(NodeType::LOOP).and_then(LoopKind::parse)
    }

    /// The `role` of a `Group` (spec 0001 §5.2), or `None` when this is not a
    /// group or it has no text `role`.
    pub fn group_role(&self) -> Option<GroupRole> {
        if self.node_type != NodeType::GROUP {
            return None;
        }
        self.attribute(AttributeKey::Role)
            .and_then(AttributeValue::as_text)
            .map(GroupRole::parse)
    }

    /// The text of the `kind` attribute when the node is of `node_type`.
    fn kind_of(&self, node_type: NodeType) -> Option<&str> {
        if self.node_type != node_type {
            return None;
        }
        self.attribute(AttributeKey::Kind)
            .and_then(AttributeValue::as_text)
    }

    /// Whether the node has no children.
    pub const fn is_leaf(&self) -> bool {
        self.children.is_empty()
    }

    /// Whether the node is synthesized (carries the empty span) and thus
    /// exempt from span containment.
    pub const fn is_synthesized(&self) -> bool {
        self.span.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::{AttributeValue, LiteralKind, LoopKind, Node, NodeType, Span, TokenKind};

    fn with_kind(node_type: NodeType, kind: Option<&str>) -> Node {
        let attributes = kind
            .map(|kind| ("kind".to_string(), AttributeValue::Text(kind.to_string())))
            .into_iter()
            .collect();
        Node::leaf(node_type, Span::new(0, 1).expect("ordered"), attributes)
    }

    #[test]
    fn kind_attributes_read_through_their_vocabularies() {
        assert_eq!(
            with_kind(NodeType::TOKEN, Some("comment")).token_kind(),
            Some(TokenKind::Comment)
        );
        assert_eq!(
            with_kind(NodeType::LITERAL, Some("none")).literal_kind(),
            Some(LiteralKind::None)
        );
        assert_eq!(
            with_kind(NodeType::LOOP, Some("while")).loop_kind(),
            Some(LoopKind::While)
        );
        // Another node type's `kind` is not read through this vocabulary.
        assert_eq!(
            with_kind(NodeType::TOKEN, Some("none")).literal_kind(),
            None
        );
        assert_eq!(
            with_kind(NodeType::LITERAL, Some("complex")).literal_kind(),
            None
        );
        assert_eq!(with_kind(NodeType::LOOP, None).loop_kind(), None);
    }

    #[test]
    fn leaf_nodes_are_one_node_subtrees() {
        let node = Node::leaf(
            NodeType::TOKEN,
            Span::new(0, 4).expect("ordered"),
            vec![("kind".to_string(), AttributeValue::Text("word".to_string()))],
        );
        assert!(node.is_leaf());
        assert_eq!(node.subtree_size, 1);
        assert_eq!(
            node.attribute("kind").and_then(|v| v.as_text()),
            Some("word")
        );
        assert!(!node.is_synthesized());
    }
}
