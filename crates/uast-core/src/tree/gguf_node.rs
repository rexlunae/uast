//! The node vocabulary of the GGUF dialect (registry id 11).

use super::{DialectId, NodeType};
use serde::{Deserialize, Serialize};

/// One node kind of the GGUF dialect.
///
/// The kinds follow the container rather than a language: a GGUF file opens with
/// a header, then a table of metadata key–value pairs, then a table of tensor
/// descriptors, and the reader in `uast-gguf` emits one node per part.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GgufNode {
    /// A whole checkpoint that may be written as several files.
    ///
    /// One `Model` per file below it, in the order the files declare. A checkpoint
    /// written as one file is a set of one, so a reader never has to ask which of
    /// the two shapes it holds.
    Set,
    /// One file of the checkpoint: its header, metadata and tensors.
    Model,
    /// The header counts: the version and the two table lengths.
    Header,
    /// One metadata key and its value.
    Metadata,
    /// One tensor descriptor: its name, shape, type and offset.
    Tensor,
}

impl GgufNode {
    /// The spec name of this kind, for tooling and for the notation.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Set => "Set",
            Self::Model => "Model",
            Self::Header => "Header",
            Self::Metadata => "Metadata",
            Self::Tensor => "Tensor",
        }
    }

    /// The kind a spec name names, the inverse of [`GgufNode::name`].
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "Set" => Self::Set,
            "Model" => Self::Model,
            "Header" => Self::Header,
            "Metadata" => Self::Metadata,
            "Tensor" => Self::Tensor,
            _ => return None,
        })
    }

    /// The (dialect, type) pair this kind serializes as (spec 0001 §4.2).
    pub const fn node_type(self) -> NodeType {
        let type_id = match self {
            Self::Set => 0x05,
            Self::Model => 0x01,
            Self::Header => 0x02,
            Self::Metadata => 0x03,
            Self::Tensor => 0x04,
        };

        NodeType::dialect(DialectId::GGUF, type_id)
    }

    /// The kind a type id names, when the type belongs to this dialect.
    pub fn from_type(node_type: NodeType) -> Option<Self> {
        if node_type.dialect != DialectId::GGUF {
            return None;
        }

        Some(match node_type.type_id {
            0x05 => Self::Set,
            0x01 => Self::Model,
            0x02 => Self::Header,
            0x03 => Self::Metadata,
            0x04 => Self::Tensor,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::GgufNode;
    use crate::{DialectId, NodeType};

    const ALL: [GgufNode; 5] = [
        GgufNode::Set,
        GgufNode::Model,
        GgufNode::Header,
        GgufNode::Metadata,
        GgufNode::Tensor,
    ];

    #[test]
    fn kinds_round_trip_through_their_type_ids() {
        for kind in ALL {
            let node_type = kind.node_type();
            assert_eq!(node_type.dialect, DialectId::GGUF);
            assert_eq!(GgufNode::from_type(node_type), Some(kind), "{kind:?}");
        }
    }

    #[test]
    fn names_round_trip_and_type_ids_stay_private() {
        for kind in ALL {
            assert_eq!(GgufNode::from_name(kind.name()), Some(kind), "{kind:?}");
        }
        assert_eq!(GgufNode::from_name("Nonsense"), None);
        assert_eq!(
            GgufNode::from_type(NodeType::dialect(DialectId::GGUF, 0x7F)),
            None
        );
        assert_eq!(GgufNode::from_type(NodeType::core(0x01)), None);
    }
}
