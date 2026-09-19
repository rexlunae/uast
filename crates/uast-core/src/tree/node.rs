use serde::{Deserialize, Serialize};

use super::{AttributeValue, NodeId, NodeType, Span};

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

    /// Looks up an attribute by key. Keys are unique and sorted within a
    /// node (spec 0001 §5.3).
    pub fn attribute(&self, key: &str) -> Option<&AttributeValue> {
        self.attributes
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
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
    use super::{AttributeValue, Node, NodeType, Span};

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
