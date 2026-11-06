//! The node vocabulary of the ext4 dialect (registry id 23).

use super::{DialectId, NodeType};
use serde::{Deserialize, Serialize};

/// One node kind of an ext4 volume.
///
/// ext4 is the first format where reading one file means following a tree: an inode names the
/// root of an **extent tree**, whose interior nodes name blocks holding more of the tree and
/// whose leaves map runs of the file onto runs of the volume. That shape is the file's layout,
/// so it is in the tree as nodes — `ExtentIndex` for an interior entry, `Extent` for a leaf —
/// rather than flattened into a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Ext4Node {
    /// The volume as a whole.
    Volume,
    /// The superblock: sizes, counts, features and the checksum over itself.
    Superblock,
    /// One block group's descriptor: where its bitmaps and inode table are.
    Group,
    /// One inode the walk from the root reached.
    Inode,
    /// One name in a directory, and the inode it names.
    Entry,
    /// An interior entry of an extent tree: a block holding the next level down.
    ExtentIndex,
    /// A leaf of an extent tree, or a run of a block map: file blocks onto volume blocks.
    Extent,
}

impl Ext4Node {
    /// The spec name of this kind, for tooling and for the notation.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Volume => "Volume",
            Self::Superblock => "Superblock",
            Self::Group => "Group",
            Self::Inode => "Inode",
            Self::Entry => "Entry",
            Self::ExtentIndex => "ExtentIndex",
            Self::Extent => "Extent",
        }
    }

    /// The kind a spec name names, the inverse of [`Ext4Node::name`].
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "Volume" => Self::Volume,
            "Superblock" => Self::Superblock,
            "Group" => Self::Group,
            "Inode" => Self::Inode,
            "Entry" => Self::Entry,
            "ExtentIndex" => Self::ExtentIndex,
            "Extent" => Self::Extent,
            _ => return None,
        })
    }

    /// The (dialect, type) pair this kind serializes as (spec 0001 §4.2).
    pub const fn node_type(self) -> NodeType {
        let type_id = match self {
            Self::Volume => 0x01,
            Self::Superblock => 0x02,
            Self::Group => 0x03,
            Self::Inode => 0x04,
            Self::Entry => 0x05,
            Self::ExtentIndex => 0x06,
            Self::Extent => 0x07,
        };

        NodeType::dialect(DialectId::EXT4, type_id)
    }

    /// The kind a type id names, when the type belongs to this dialect.
    pub fn from_type(node_type: NodeType) -> Option<Self> {
        if node_type.dialect != DialectId::EXT4 {
            return None;
        }

        Some(match node_type.type_id {
            0x01 => Self::Volume,
            0x02 => Self::Superblock,
            0x03 => Self::Group,
            0x04 => Self::Inode,
            0x05 => Self::Entry,
            0x06 => Self::ExtentIndex,
            0x07 => Self::Extent,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::Ext4Node;
    use crate::{DialectId, NodeType};

    const ALL: [Ext4Node; 7] = [
        Ext4Node::Volume,
        Ext4Node::Superblock,
        Ext4Node::Group,
        Ext4Node::Inode,
        Ext4Node::Entry,
        Ext4Node::ExtentIndex,
        Ext4Node::Extent,
    ];

    #[test]
    fn kinds_round_trip_through_their_type_ids() {
        for kind in ALL {
            let node_type = kind.node_type();
            assert_eq!(node_type.dialect, DialectId::EXT4);
            assert_eq!(Ext4Node::from_type(node_type), Some(kind), "{kind:?}");
        }
    }

    #[test]
    fn names_round_trip_and_foreign_types_are_refused() {
        for kind in ALL {
            assert_eq!(Ext4Node::from_name(kind.name()), Some(kind), "{kind:?}");
        }
        assert_eq!(
            Ext4Node::from_type(NodeType::dialect(DialectId::EXT4, 0x7F)),
            None
        );
        assert_eq!(
            Ext4Node::from_type(NodeType::dialect(DialectId::SQUASHFS, 0x01)),
            None
        );
    }
}
