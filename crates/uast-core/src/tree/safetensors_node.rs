//! The node vocabulary of the safetensors dialect (registry id 12).

use super::{DialectId, NodeType};
use serde::{Deserialize, Serialize};

/// One node kind of the safetensors dialect.
///
/// The kinds follow the container: a file opens with the byte length of a JSON
/// header, the header holds an optional metadata map and one descriptor per
/// tensor, and the descriptors address a payload that follows them. The reader
/// in `uast-safetensors` emits one node per part.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SafetensorsNode {
    /// The file as a whole: its header, its metadata and its tensors.
    Checkpoint,
    /// The header: how long it is and where the payload begins.
    Header,
    /// One entry of the header's `__metadata__` map.
    Metadata,
    /// One tensor descriptor: its name, dtype, shape and byte range.
    Tensor,
    /// One checkpoint as a *set* of shards, which is what a release is when the
    /// weights are too large for one file.
    Set,
}

impl SafetensorsNode {
    /// The spec name of this kind, for tooling and for the notation.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Checkpoint => "Checkpoint",
            Self::Header => "Header",
            Self::Metadata => "Metadata",
            Self::Tensor => "Tensor",
            Self::Set => "Set",
        }
    }

    /// The kind a spec name names, the inverse of [`SafetensorsNode::name`].
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "Checkpoint" => Self::Checkpoint,
            "Header" => Self::Header,
            "Metadata" => Self::Metadata,
            "Tensor" => Self::Tensor,
            "Set" => Self::Set,
            _ => return None,
        })
    }

    /// The (dialect, type) pair this kind serializes as (spec 0001 §4.2).
    pub const fn node_type(self) -> NodeType {
        let type_id = match self {
            Self::Checkpoint => 0x01,
            Self::Header => 0x02,
            Self::Metadata => 0x03,
            Self::Tensor => 0x04,
            Self::Set => 0x05,
        };

        NodeType::dialect(DialectId::SAFETENSORS, type_id)
    }

    /// The kind a type id names, when the type belongs to this dialect.
    pub fn from_type(node_type: NodeType) -> Option<Self> {
        if node_type.dialect != DialectId::SAFETENSORS {
            return None;
        }

        Some(match node_type.type_id {
            0x01 => Self::Checkpoint,
            0x02 => Self::Header,
            0x03 => Self::Metadata,
            0x04 => Self::Tensor,
            0x05 => Self::Set,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::SafetensorsNode;
    use crate::{DialectId, NodeType};

    const ALL: [SafetensorsNode; 5] = [
        SafetensorsNode::Checkpoint,
        SafetensorsNode::Header,
        SafetensorsNode::Metadata,
        SafetensorsNode::Tensor,
        SafetensorsNode::Set,
    ];

    #[test]
    fn kinds_round_trip_through_their_type_ids() {
        for kind in ALL {
            let node_type = kind.node_type();
            assert_eq!(node_type.dialect, DialectId::SAFETENSORS);
            assert_eq!(
                SafetensorsNode::from_type(node_type),
                Some(kind),
                "{kind:?}"
            );
        }
    }

    #[test]
    fn names_round_trip_and_type_ids_stay_private() {
        for kind in ALL {
            assert_eq!(
                SafetensorsNode::from_name(kind.name()),
                Some(kind),
                "{kind:?}"
            );
        }
        assert_eq!(SafetensorsNode::from_name("Nonsense"), None);
        assert_eq!(
            SafetensorsNode::from_type(NodeType::dialect(DialectId::SAFETENSORS, 0x7F)),
            None
        );
        assert_eq!(SafetensorsNode::from_type(NodeType::core(0x01)), None);
    }
}
