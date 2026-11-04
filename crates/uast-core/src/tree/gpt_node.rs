//! The node vocabulary of the GUID partition table dialect (registry id 13).

use super::{DialectId, NodeType};
use serde::{Deserialize, Serialize};

/// One node kind of the GUID partition table.
///
/// A disk's layout is four things: the header at LBA 1, the array of entries it
/// points at, one node per entry, and the backup copy of the whole thing at the
/// last sector — which is why the kinds follow the format and not the reader.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GptNode {
    /// The disk as a whole: its two tables and its partitions.
    Disk,
    /// The header at LBA 1: the revision, the geometry and the two checksums.
    Header,
    /// One partition entry: its type, its identifier, its address range.
    Partition,
}

impl GptNode {
    /// The spec name of this kind, for tooling and for the notation.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Disk => "Disk",
            Self::Header => "Header",
            Self::Partition => "Partition",
        }
    }

    /// The kind a spec name names, the inverse of [`GptNode::name`].
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "Disk" => Self::Disk,
            "Header" => Self::Header,
            "Partition" => Self::Partition,
            _ => return None,
        })
    }

    /// The (dialect, type) pair this kind serializes as (spec 0001 §4.2).
    pub const fn node_type(self) -> NodeType {
        let type_id = match self {
            Self::Disk => 0x01,
            Self::Header => 0x02,
            Self::Partition => 0x03,
        };

        NodeType::dialect(DialectId::GPT, type_id)
    }

    /// The kind a type id names, when the type belongs to this dialect.
    pub fn from_type(node_type: NodeType) -> Option<Self> {
        if node_type.dialect != DialectId::GPT {
            return None;
        }

        Some(match node_type.type_id {
            0x01 => Self::Disk,
            0x02 => Self::Header,
            0x03 => Self::Partition,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::GptNode;
    use crate::{DialectId, NodeType};

    const ALL: [GptNode; 3] = [GptNode::Disk, GptNode::Header, GptNode::Partition];

    #[test]
    fn kinds_round_trip_through_their_type_ids() {
        for kind in ALL {
            let node_type = kind.node_type();
            assert_eq!(node_type.dialect, DialectId::GPT);
            assert_eq!(GptNode::from_type(node_type), Some(kind), "{kind:?}");
        }
    }

    #[test]
    fn names_round_trip_and_foreign_types_are_refused() {
        for kind in ALL {
            assert_eq!(GptNode::from_name(kind.name()), Some(kind), "{kind:?}");
        }
        assert_eq!(GptNode::from_name("Nonsense"), None);
        assert_eq!(
            GptNode::from_type(NodeType::dialect(DialectId::GPT, 0x7F)),
            None
        );
        assert_eq!(GptNode::from_type(NodeType::core(0x01)), None);
    }
}
