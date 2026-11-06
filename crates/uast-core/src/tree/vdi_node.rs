//! The node vocabulary of the VDI dialect (registry id 20).

use super::{DialectId, NodeType};
use serde::{Deserialize, Serialize};

/// One node kind of a VDI image.
///
/// The format opens with a line of text naming the tool that wrote it, states itself in a
/// header whose signature is at byte 64 rather than byte 0, and addresses its payload in
/// fixed-size blocks through a map of 32-bit entries — so, as in VHD, a block is the unit
/// that has an address, and whether it is in the file is the question the map answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VdiNode {
    /// The image as a whole.
    Image,
    /// The header: the kind, the geometry, the block size and where the map and data are.
    Header,
    /// One block of the payload: where it is, and whether it is there at all.
    Block,
}

impl VdiNode {
    /// The spec name of this kind, for tooling and for the notation.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Image => "Image",
            Self::Header => "Header",
            Self::Block => "Block",
        }
    }

    /// The kind a spec name names, the inverse of [`VdiNode::name`].
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "Image" => Self::Image,
            "Header" => Self::Header,
            "Block" => Self::Block,
            _ => return None,
        })
    }

    /// The (dialect, type) pair this kind serializes as (spec 0001 §4.2).
    pub const fn node_type(self) -> NodeType {
        let type_id = match self {
            Self::Image => 0x01,
            Self::Header => 0x02,
            Self::Block => 0x03,
        };

        NodeType::dialect(DialectId::VDI, type_id)
    }

    /// The kind a type id names, when the type belongs to this dialect.
    pub fn from_type(node_type: NodeType) -> Option<Self> {
        if node_type.dialect != DialectId::VDI {
            return None;
        }

        Some(match node_type.type_id {
            0x01 => Self::Image,
            0x02 => Self::Header,
            0x03 => Self::Block,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::VdiNode;
    use crate::{DialectId, NodeType};

    const ALL: [VdiNode; 3] = [VdiNode::Image, VdiNode::Header, VdiNode::Block];

    #[test]
    fn kinds_round_trip_through_their_type_ids() {
        for kind in ALL {
            let node_type = kind.node_type();
            assert_eq!(node_type.dialect, DialectId::VDI);
            assert_eq!(VdiNode::from_type(node_type), Some(kind), "{kind:?}");
        }
    }

    #[test]
    fn names_round_trip_and_foreign_types_are_refused() {
        for kind in ALL {
            assert_eq!(VdiNode::from_name(kind.name()), Some(kind), "{kind:?}");
        }
        assert_eq!(VdiNode::from_name("Footer"), None);
        assert_eq!(
            VdiNode::from_type(NodeType::dialect(DialectId::VDI, 0x7F)),
            None
        );
        // VHD's ids are not this vocabulary's, even though both address blocks.
        assert_eq!(
            VdiNode::from_type(NodeType::dialect(DialectId::VHD, 0x01)),
            None
        );
    }
}
