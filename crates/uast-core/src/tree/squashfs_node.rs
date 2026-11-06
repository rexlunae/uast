//! The node vocabulary of the squashfs dialect (registry id 22).

use super::{DialectId, NodeType};
use serde::{Deserialize, Serialize};

/// One node kind of a squashfs image.
///
/// squashfs is the first filesystem in the disk family, and the first format whose *structure*
/// is compressed: the superblock is plain, and the inode table, directory table, fragment table
/// and id table are all made of compressed metadata blocks. The tree is the filesystem's
/// inodes, with a directory's entries under it and a file's data blocks under it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SquashfsNode {
    /// The image as a whole.
    Image,
    /// The superblock: counts, sizes, flags and where every table is.
    Superblock,
    /// One inode: a file, directory, link, device or IPC endpoint.
    Inode,
    /// One name in a directory, and the inode it names.
    Entry,
    /// One data block of a file: where it is, and how it is stored.
    Block,
    /// One fragment block, which holds the tails of small files.
    Fragment,
}

impl SquashfsNode {
    /// The spec name of this kind, for tooling and for the notation.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Image => "Image",
            Self::Superblock => "Superblock",
            Self::Inode => "Inode",
            Self::Entry => "Entry",
            Self::Block => "Block",
            Self::Fragment => "Fragment",
        }
    }

    /// The kind a spec name names, the inverse of [`SquashfsNode::name`].
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "Image" => Self::Image,
            "Superblock" => Self::Superblock,
            "Inode" => Self::Inode,
            "Entry" => Self::Entry,
            "Block" => Self::Block,
            "Fragment" => Self::Fragment,
            _ => return None,
        })
    }

    /// The (dialect, type) pair this kind serializes as (spec 0001 §4.2).
    pub const fn node_type(self) -> NodeType {
        let type_id = match self {
            Self::Image => 0x01,
            Self::Superblock => 0x02,
            Self::Inode => 0x03,
            Self::Entry => 0x04,
            Self::Block => 0x05,
            Self::Fragment => 0x06,
        };

        NodeType::dialect(DialectId::SQUASHFS, type_id)
    }

    /// The kind a type id names, when the type belongs to this dialect.
    pub fn from_type(node_type: NodeType) -> Option<Self> {
        if node_type.dialect != DialectId::SQUASHFS {
            return None;
        }

        Some(match node_type.type_id {
            0x01 => Self::Image,
            0x02 => Self::Superblock,
            0x03 => Self::Inode,
            0x04 => Self::Entry,
            0x05 => Self::Block,
            0x06 => Self::Fragment,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::SquashfsNode;
    use crate::{DialectId, NodeType};

    const ALL: [SquashfsNode; 6] = [
        SquashfsNode::Image,
        SquashfsNode::Superblock,
        SquashfsNode::Inode,
        SquashfsNode::Entry,
        SquashfsNode::Block,
        SquashfsNode::Fragment,
    ];

    #[test]
    fn kinds_round_trip_through_their_type_ids() {
        for kind in ALL {
            let node_type = kind.node_type();
            assert_eq!(node_type.dialect, DialectId::SQUASHFS);
            assert_eq!(SquashfsNode::from_type(node_type), Some(kind), "{kind:?}");
        }
    }

    #[test]
    fn names_round_trip_and_foreign_types_are_refused() {
        for kind in ALL {
            assert_eq!(SquashfsNode::from_name(kind.name()), Some(kind), "{kind:?}");
        }
        assert_eq!(
            SquashfsNode::from_type(NodeType::dialect(DialectId::SQUASHFS, 0x7F)),
            None
        );
        assert_eq!(
            SquashfsNode::from_type(NodeType::dialect(DialectId::VMDK, 0x01)),
            None
        );
    }
}
