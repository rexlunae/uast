//! The node vocabulary of the master boot record dialect (registry id 14).

use super::{DialectId, NodeType};
use serde::{Deserialize, Serialize};

/// One node kind of the master boot record.
///
/// The first sector of a disk holds executable code and four partition records,
/// and on a modern disk one of those records is a protective placeholder covering
/// the GUID table that follows. The kinds are the sector, its records and the
/// disk that holds them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MbrNode {
    /// The disk as a whole.
    Disk,
    /// The boot record: its signature and the disk identifier at byte 440.
    Record,
    /// One of the four partition records.
    Partition,
}

impl MbrNode {
    /// The spec name of this kind, for tooling and for the notation.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Disk => "Disk",
            Self::Record => "Record",
            Self::Partition => "Partition",
        }
    }

    /// The kind a spec name names, the inverse of [`MbrNode::name`].
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "Disk" => Self::Disk,
            "Record" => Self::Record,
            "Partition" => Self::Partition,
            _ => return None,
        })
    }

    /// The (dialect, type) pair this kind serializes as (spec 0001 §4.2).
    pub const fn node_type(self) -> NodeType {
        let type_id = match self {
            Self::Disk => 0x01,
            Self::Record => 0x02,
            Self::Partition => 0x03,
        };

        NodeType::dialect(DialectId::MBR, type_id)
    }

    /// The kind a type id names, when the type belongs to this dialect.
    pub fn from_type(node_type: NodeType) -> Option<Self> {
        if node_type.dialect != DialectId::MBR {
            return None;
        }

        Some(match node_type.type_id {
            0x01 => Self::Disk,
            0x02 => Self::Record,
            0x03 => Self::Partition,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::MbrNode;
    use crate::{DialectId, NodeType};

    const ALL: [MbrNode; 3] = [MbrNode::Disk, MbrNode::Record, MbrNode::Partition];

    #[test]
    fn kinds_round_trip_through_their_type_ids() {
        for kind in ALL {
            let node_type = kind.node_type();
            assert_eq!(node_type.dialect, DialectId::MBR);
            assert_eq!(MbrNode::from_type(node_type), Some(kind), "{kind:?}");
        }
    }

    #[test]
    fn names_round_trip_and_foreign_types_are_refused() {
        for kind in ALL {
            assert_eq!(MbrNode::from_name(kind.name()), Some(kind), "{kind:?}");
        }
        assert_eq!(
            MbrNode::from_type(NodeType::dialect(DialectId::MBR, 0x7F)),
            None
        );
        assert_eq!(MbrNode::from_type(NodeType::core(0x01)), None);
    }
}
