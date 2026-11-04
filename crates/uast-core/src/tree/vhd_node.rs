//! The node vocabulary of the VHD dialect (registry id 17).

use super::{DialectId, NodeType};
use serde::{Deserialize, Serialize};

/// One node kind of a VHD image.
///
/// The format states itself in a 512-byte footer that is the **last** thing in the
/// file. A dynamic image adds a 1 024-byte header and a block allocation table in
/// front of the payload, and the payload is addressed in fixed-size blocks whose
/// sectors are marked present or absent by a bitmap — so a block, not a sector, is
/// the unit that has an address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VhdNode {
    /// The image as a whole.
    Image,
    /// The footer: the image kind, the size, the geometry and the checksum.
    Footer,
    /// The dynamic header: where the allocation table is and how big a block is.
    Header,
    /// One block of the payload: where it is, and whether it is there at all.
    Block,
}

impl VhdNode {
    /// The spec name of this kind, for tooling and for the notation.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Image => "Image",
            Self::Footer => "Footer",
            Self::Header => "Header",
            Self::Block => "Block",
        }
    }

    /// The kind a spec name names, the inverse of [`VhdNode::name`].
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "Image" => Self::Image,
            "Footer" => Self::Footer,
            "Header" => Self::Header,
            "Block" => Self::Block,
            _ => return None,
        })
    }

    /// The (dialect, type) pair this kind serializes as (spec 0001 §4.2).
    pub const fn node_type(self) -> NodeType {
        let type_id = match self {
            Self::Image => 0x01,
            Self::Footer => 0x02,
            Self::Header => 0x03,
            Self::Block => 0x04,
        };

        NodeType::dialect(DialectId::VHD, type_id)
    }

    /// The kind a type id names, when the type belongs to this dialect.
    pub fn from_type(node_type: NodeType) -> Option<Self> {
        if node_type.dialect != DialectId::VHD {
            return None;
        }

        Some(match node_type.type_id {
            0x01 => Self::Image,
            0x02 => Self::Footer,
            0x03 => Self::Header,
            0x04 => Self::Block,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::VhdNode;
    use crate::{DialectId, NodeType};

    const ALL: [VhdNode; 4] = [
        VhdNode::Image,
        VhdNode::Footer,
        VhdNode::Header,
        VhdNode::Block,
    ];

    #[test]
    fn kinds_round_trip_through_their_type_ids() {
        for kind in ALL {
            let node_type = kind.node_type();
            assert_eq!(node_type.dialect, DialectId::VHD);
            assert_eq!(VhdNode::from_type(node_type), Some(kind), "{kind:?}");
        }
    }

    #[test]
    fn names_round_trip_and_foreign_types_are_refused() {
        for kind in ALL {
            assert_eq!(VhdNode::from_name(kind.name()), Some(kind), "{kind:?}");
        }
        assert_eq!(
            VhdNode::from_type(NodeType::dialect(DialectId::VHD, 0x7F)),
            None
        );
        // The qcow2 vocabulary's ids are not this one's.
        assert_eq!(
            VhdNode::from_type(NodeType::dialect(DialectId::QCOW2, 0x01)),
            None
        );
    }
}
