//! The node vocabulary of the FAT dialect (registry id 24).

use super::{DialectId, NodeType};
use serde::{Deserialize, Serialize};

/// One node kind of a FAT volume.
///
/// FAT is the cheapest real filesystem and the first **namespace** in the family where a file
/// is a chain rather than a tree: its data is a linked list of clusters in the allocation
/// table. Entries nest the way the directories do, so a path is the walk that reaches an entry
/// rather than an attribute, and a file's chain is its `Run` children in chain order — one per
/// contiguous stretch, so a file in three fragments is three nodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FatNode {
    /// The volume as a whole.
    Volume,
    /// The boot sector's parameter block: the geometry everything else is found by.
    BootSector,
    /// One directory entry: a file or a directory, with its short and long names.
    Entry,
    /// One contiguous stretch of a chain.
    Run,
}

impl FatNode {
    /// The spec name of this kind, for tooling and for the notation.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Volume => "Volume",
            Self::BootSector => "BootSector",
            Self::Entry => "Entry",
            Self::Run => "Run",
        }
    }

    /// The kind a spec name names, the inverse of [`FatNode::name`].
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "Volume" => Self::Volume,
            "BootSector" => Self::BootSector,
            "Entry" => Self::Entry,
            "Run" => Self::Run,
            _ => return None,
        })
    }

    /// The (dialect, type) pair this kind serializes as (spec 0001 §4.2).
    pub const fn node_type(self) -> NodeType {
        let type_id = match self {
            Self::Volume => 0x01,
            Self::BootSector => 0x02,
            Self::Entry => 0x03,
            Self::Run => 0x04,
        };

        NodeType::dialect(DialectId::FAT, type_id)
    }

    /// The kind a type id names, when the type belongs to this dialect.
    pub fn from_type(node_type: NodeType) -> Option<Self> {
        if node_type.dialect != DialectId::FAT {
            return None;
        }

        Some(match node_type.type_id {
            0x01 => Self::Volume,
            0x02 => Self::BootSector,
            0x03 => Self::Entry,
            0x04 => Self::Run,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::FatNode;
    use crate::{DialectId, NodeType};

    const ALL: [FatNode; 4] = [
        FatNode::Volume,
        FatNode::BootSector,
        FatNode::Entry,
        FatNode::Run,
    ];

    #[test]
    fn kinds_round_trip_through_their_type_ids() {
        for kind in ALL {
            let node_type = kind.node_type();
            assert_eq!(node_type.dialect, DialectId::FAT);
            assert_eq!(FatNode::from_type(node_type), Some(kind), "{kind:?}");
        }
    }

    #[test]
    fn names_round_trip_and_foreign_types_are_refused() {
        for kind in ALL {
            assert_eq!(FatNode::from_name(kind.name()), Some(kind), "{kind:?}");
        }
        assert_eq!(
            FatNode::from_type(NodeType::dialect(DialectId::FAT, 0x7F)),
            None
        );
        assert_eq!(
            FatNode::from_type(NodeType::dialect(DialectId::EXT4, 0x01)),
            None
        );
    }
}
