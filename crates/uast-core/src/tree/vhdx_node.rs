//! The node vocabulary of the VHDX dialect (registry id 18).

use super::{DialectId, NodeType};
use serde::{Deserialize, Serialize};

/// One node kind of a VHDX image.
///
/// The format is VHD's successor and states itself differently: a header and a region table, each
/// written at two fixed offsets, and a block allocation table whose location the region table
/// names. The kinds follow those parts — and the two headers are both nodes, because which of the
/// two the image is described by is a fact rather than a position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VhdxNode {
    /// The image as a whole.
    Image,
    /// One of the two headers, with its sequence number and whether it is the current one.
    Header,
    /// One region the region table places: the block table or the metadata.
    Region,
    /// One block of the payload: where it is, and whether it is there at all.
    Block,
}

impl VhdxNode {
    /// The spec name of this kind, for tooling and for the notation.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Image => "Image",
            Self::Header => "Header",
            Self::Region => "Region",
            Self::Block => "Block",
        }
    }

    /// The kind a spec name names, the inverse of [`VhdxNode::name`].
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "Image" => Self::Image,
            "Header" => Self::Header,
            "Region" => Self::Region,
            "Block" => Self::Block,
            _ => return None,
        })
    }

    /// The (dialect, type) pair this kind serializes as (spec 0001 §4.2).
    pub const fn node_type(self) -> NodeType {
        let type_id = match self {
            Self::Image => 0x01,
            Self::Header => 0x02,
            Self::Region => 0x03,
            Self::Block => 0x04,
        };

        NodeType::dialect(DialectId::VHDX, type_id)
    }

    /// The kind a type id names, when the type belongs to this dialect.
    pub fn from_type(node_type: NodeType) -> Option<Self> {
        if node_type.dialect != DialectId::VHDX {
            return None;
        }

        Some(match node_type.type_id {
            0x01 => Self::Image,
            0x02 => Self::Header,
            0x03 => Self::Region,
            0x04 => Self::Block,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::VhdxNode;
    use crate::{DialectId, NodeType};

    const ALL: [VhdxNode; 4] = [
        VhdxNode::Image,
        VhdxNode::Header,
        VhdxNode::Region,
        VhdxNode::Block,
    ];

    #[test]
    fn kinds_round_trip_through_their_type_ids() {
        for kind in ALL {
            let node_type = kind.node_type();
            assert_eq!(node_type.dialect, DialectId::VHDX);
            assert_eq!(VhdxNode::from_type(node_type), Some(kind), "{kind:?}");
        }
    }

    #[test]
    fn names_round_trip_and_foreign_types_are_refused() {
        for kind in ALL {
            assert_eq!(VhdxNode::from_name(kind.name()), Some(kind), "{kind:?}");
        }
        assert_eq!(
            VhdxNode::from_type(NodeType::dialect(DialectId::VHDX, 0x7F)),
            None
        );
        // VHD's ids and names are not this vocabulary's, even though the files are cousins.
        assert_eq!(
            VhdxNode::from_type(NodeType::dialect(DialectId::VHD, 0x01)),
            None
        );
    }
}
