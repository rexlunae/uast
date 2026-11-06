//! The node vocabulary of the tokenizer dialect (registry id 19).

use super::{DialectId, NodeType};
use serde::{Deserialize, Serialize};

/// One node kind of a tokenizer's configuration.
///
/// A `tokenizer.json` is a JSON document, and what makes it a grammar rather than data is that
/// its parts are a closed set: a model kind, a vocabulary whose ids *are* positions, a merge
/// table whose rows are pairs, added tokens with seven flags each, and a pipeline of named
/// components. The kinds follow those parts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TokenizerNode {
    /// The tokenizer as a whole.
    Tokenizer,
    /// The model: which algorithm the vocabulary is read by.
    Model,
    /// One vocabulary entry: a token and the id that addresses it.
    Token,
    /// One merge rule: the pair of tokens it joins.
    Merge,
    /// One added token: a string the vocabulary appends with its own flags.
    AddedToken,
    /// One stage of the pipeline that normalizes, splits, post-processes or decodes.
    Component,
}

impl TokenizerNode {
    /// The spec name of this kind, for tooling and for the notation.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Tokenizer => "Tokenizer",
            Self::Model => "Model",
            Self::Token => "Token",
            Self::Merge => "Merge",
            Self::AddedToken => "AddedToken",
            Self::Component => "Component",
        }
    }

    /// The kind a spec name names, the inverse of [`TokenizerNode::name`].
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "Tokenizer" => Self::Tokenizer,
            "Model" => Self::Model,
            "Token" => Self::Token,
            "Merge" => Self::Merge,
            "AddedToken" => Self::AddedToken,
            "Component" => Self::Component,
            _ => return None,
        })
    }

    /// The (dialect, type) pair this kind serializes as (spec 0001 §4.2).
    pub const fn node_type(self) -> NodeType {
        let type_id = match self {
            Self::Tokenizer => 0x01,
            Self::Model => 0x02,
            Self::Token => 0x03,
            Self::Merge => 0x04,
            Self::AddedToken => 0x05,
            Self::Component => 0x06,
        };

        NodeType::dialect(DialectId::TOKENIZER, type_id)
    }

    /// The kind a type id names, when the type belongs to this dialect.
    pub fn from_type(node_type: NodeType) -> Option<Self> {
        if node_type.dialect != DialectId::TOKENIZER {
            return None;
        }

        Some(match node_type.type_id {
            0x01 => Self::Tokenizer,
            0x02 => Self::Model,
            0x03 => Self::Token,
            0x04 => Self::Merge,
            0x05 => Self::AddedToken,
            0x06 => Self::Component,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::TokenizerNode;
    use crate::{DialectId, NodeType};

    const ALL: [TokenizerNode; 6] = [
        TokenizerNode::Tokenizer,
        TokenizerNode::Model,
        TokenizerNode::Token,
        TokenizerNode::Merge,
        TokenizerNode::AddedToken,
        TokenizerNode::Component,
    ];

    #[test]
    fn kinds_round_trip_through_their_type_ids() {
        for kind in ALL {
            let node_type = kind.node_type();
            assert_eq!(node_type.dialect, DialectId::TOKENIZER);
            assert_eq!(TokenizerNode::from_type(node_type), Some(kind), "{kind:?}");
        }
    }

    #[test]
    fn names_round_trip_and_foreign_types_are_refused() {
        for kind in ALL {
            assert_eq!(
                TokenizerNode::from_name(kind.name()),
                Some(kind),
                "{kind:?}"
            );
        }
        assert_eq!(
            TokenizerNode::from_type(NodeType::dialect(DialectId::TOKENIZER, 0x7F)),
            None
        );
        // JSON's ids are not this vocabulary's, though a tokenizer is a JSON document.
        assert_eq!(
            TokenizerNode::from_type(NodeType::dialect(DialectId::JSON, 0x01)),
            None
        );
    }
}
