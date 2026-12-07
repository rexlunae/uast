//! Checked mapping of a syntax-tree node onto a spine node type.
//!
//! A dialect announces what it is about to emit, and the bridge refuses a
//! mapping the spine cannot represent rather than discovering it later from
//! `Tree::check`. The distinction matters because the tree-level check runs on
//! real corpus input, far from the mapping that was wrong: a dialect could
//! compile, pass hand-written tests, and then reject every file containing a
//! string literal.

use crate::tree::{GroupRole, LiteralKind, MappingError};
use crate::{AttributeValue, NodeType, TokenKind};

/// A spine node type together with the attributes the spine requires.
///
/// Construct one through [`structural`], [`leaf`], [`token`] or [`literal`];
/// those reject a combination the spine would refuse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Emitted {
    node_type: NodeType,
    attributes: Vec<(String, AttributeValue)>,
}

impl Emitted {
    /// The node type to emit.
    pub fn node_type(&self) -> NodeType {
        self.node_type
    }

    /// Consumes this value into the pair `TreeBuilder` takes.
    pub fn into_parts(self) -> (NodeType, Vec<(String, AttributeValue)>) {
        (self.node_type, self.attributes)
    }

    /// Whether a node of this type may have children (spec 0001 §5.2).
    pub fn accepts_children(&self) -> bool {
        !is_leaf_only(self.node_type)
    }
}

/// Whether `node_type` is one of the spine's leaf types (spec 0001 §5.2).
pub const fn is_leaf_only(node_type: NodeType) -> bool {
    matches!(
        node_type,
        NodeType::TOKEN
            | NodeType::HOLE
            | NodeType::DISCOURSE_MARKER
            | NodeType::STRING
            | NodeType::NUMBER
            | NodeType::BOOLEAN
            | NodeType::NULL
            | NodeType::NAME
            | NodeType::LITERAL
            | NodeType::PARAMETER
            | NodeType::IMPORT
    )
}

/// A structural node, which may carry children.
pub fn structural(
    node_type: NodeType,
    attributes: Vec<(String, AttributeValue)>,
) -> Result<Emitted, MappingError> {
    if is_leaf_only(node_type) {
        return Err(MappingError::new(format!(
            "{node_type:?} is a leaf type and cannot be structural; use leaf() or a Group"
        )));
    }
    Ok(Emitted {
        node_type,
        attributes,
    })
}

/// A leaf of the given type.
pub fn leaf(
    node_type: NodeType,
    attributes: Vec<(String, AttributeValue)>,
) -> Result<Emitted, MappingError> {
    Ok(Emitted {
        node_type,
        attributes,
    })
}

/// A `Token` leaf whose `kind` is a known [`TokenKind`].
pub fn token(kind: TokenKind, role: Option<&str>) -> Result<Emitted, MappingError> {
    let mut attributes = vec![(
        "kind".to_string(),
        AttributeValue::Text(kind.as_str().to_string()),
    )];
    if let Some(role) = role {
        attributes.push(("role".to_string(), AttributeValue::Text(role.to_string())));
    }
    leaf(NodeType::TOKEN, attributes)
}

/// A `Literal` leaf whose `kind` is in the spine's literal vocabulary.
pub fn literal(kind: LiteralKind) -> Result<Emitted, MappingError> {
    leaf(
        NodeType::LITERAL,
        vec![(
            "kind".to_string(),
            AttributeValue::Text(kind.as_str().to_string()),
        )],
    )
}

/// A `Group` carrying a dialect's own role tag, written as given (spec 0001
/// §5.2: the role is a free tag). A tree-sitter dialect passes the grammar's
/// node kind. For the spine's operator and parenthesis roles use
/// [`role_group`], which writes their canonical spelling.
pub fn group(role: &str) -> Result<Emitted, MappingError> {
    structural(
        NodeType::GROUP,
        vec![("role".to_string(), AttributeValue::Text(role.to_string()))],
    )
}

/// A `Group` carrying `role`, written in its canonical spelling
/// (`binop:+`, `unop:not`, `paren`, or an [`Other`](GroupRole::Other) tag as
/// it is).
pub fn role_group(role: &GroupRole) -> Result<Emitted, MappingError> {
    structural(
        NodeType::GROUP,
        vec![("role".to_string(), AttributeValue::Text(role.to_string()))],
    )
}
/// A `Name` leaf holding an identifier's text.
pub fn name(text: String) -> Result<Emitted, MappingError> {
    leaf(
        NodeType::NAME,
        vec![("identifier".to_string(), AttributeValue::Text(text))],
    )
}

#[cfg(test)]
mod tests {
    use super::{group, literal, role_group, structural, token};
    use crate::{
        BinaryOperator, GroupRole, LiteralKind, Node, NodeType, Span, TokenKind, is_leaf_only,
    };

    fn emitted_role(emitted: super::Emitted) -> Option<GroupRole> {
        let (node_type, attributes) = emitted.into_parts();
        Node::leaf(node_type, Span::new(0, 1).expect("ordered"), attributes).group_role()
    }

    #[test]
    fn group_roles_round_trip_through_the_attribute() {
        for role in [
            GroupRole::Binary(BinaryOperator::FloorDivide),
            GroupRole::Paren,
            GroupRole::Other("lambda".to_string()),
        ] {
            assert_eq!(emitted_role(role_group(&role).unwrap()), Some(role));
        }
        // A dialect's tag is written as given and read in the vocabulary.
        let (_, attributes) = group("parenthesized_expression").unwrap().into_parts();
        assert_eq!(attributes[0].1.as_text(), Some("parenthesized_expression"));
        assert_eq!(
            emitted_role(group("parenthesized_expression").unwrap()),
            Some(GroupRole::Paren)
        );
    }

    #[test]
    fn a_leaf_type_cannot_be_structural() {
        assert!(structural(NodeType::LITERAL, Vec::new()).is_err());
        assert!(structural(NodeType::MODULE, Vec::new()).is_ok());
    }

    #[test]
    fn literal_kinds_use_the_specified_vocabulary() {
        for kind in LiteralKind::ALL {
            let (node_type, attributes) = literal(kind).unwrap().into_parts();
            assert_eq!(node_type, NodeType::LITERAL);
            let read = Node::leaf(node_type, Span::new(0, 1).expect("ordered"), attributes);
            assert_eq!(read.literal_kind(), Some(kind));
        }
    }

    #[test]
    fn token_kinds_round_trip_through_the_attribute() {
        for kind in [
            TokenKind::Word,
            TokenKind::Number,
            TokenKind::Symbol,
            TokenKind::Whitespace,
            TokenKind::Comment,
            TokenKind::Other,
        ] {
            let (_, attributes) = token(kind, Some("fn")).unwrap().into_parts();
            let text = attributes
                .iter()
                .find(|(k, _)| k == "kind")
                .and_then(|(_, v)| v.as_text())
                .expect("kind attribute");
            assert_eq!(TokenKind::parse(text), Some(kind), "{text}");
        }
    }

    #[test]
    fn leaf_types_accept_no_children() {
        assert!(is_leaf_only(NodeType::TOKEN));
        assert!(is_leaf_only(NodeType::LITERAL));
        assert!(!is_leaf_only(NodeType::GROUP));
    }
}
