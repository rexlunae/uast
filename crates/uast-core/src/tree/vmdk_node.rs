//! The node vocabulary of the VMDK dialect (registry id 21).

use super::{DialectId, NodeType};
use serde::{Deserialize, Serialize};

/// One node kind of a VMDK disk.
///
/// VMDK is a family rather than a file: a **descriptor** — a few lines of text — says what
/// the disk is and names the **extents** that hold it, and a **sparse** extent maps the disk
/// onto itself in grains, through a directory of grain tables. The descriptor may be a file of
/// its own or embedded in the sparse extent, so an image node has a descriptor, a header, or
/// both.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VmdkNode {
    /// The disk as one file states it.
    Image,
    /// A sparse extent's binary header: the capacity, the grain size, where the tables are.
    Header,
    /// The text that says what the disk is and which extents hold it.
    Descriptor,
    /// One extent the descriptor names: its access, its length, its kind and its file.
    Extent,
    /// One grain table: the map for a run of grains.
    GrainTable,
    /// One grain the table maps to something other than nothing.
    Grain,
}

impl VmdkNode {
    /// The spec name of this kind, for tooling and for the notation.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Image => "Image",
            Self::Header => "Header",
            Self::Descriptor => "Descriptor",
            Self::Extent => "Extent",
            Self::GrainTable => "GrainTable",
            Self::Grain => "Grain",
        }
    }

    /// The kind a spec name names, the inverse of [`VmdkNode::name`].
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "Image" => Self::Image,
            "Header" => Self::Header,
            "Descriptor" => Self::Descriptor,
            "Extent" => Self::Extent,
            "GrainTable" => Self::GrainTable,
            "Grain" => Self::Grain,
            _ => return None,
        })
    }

    /// The (dialect, type) pair this kind serializes as (spec 0001 §4.2).
    pub const fn node_type(self) -> NodeType {
        let type_id = match self {
            Self::Image => 0x01,
            Self::Header => 0x02,
            Self::Descriptor => 0x03,
            Self::Extent => 0x04,
            Self::GrainTable => 0x05,
            Self::Grain => 0x06,
        };

        NodeType::dialect(DialectId::VMDK, type_id)
    }

    /// The kind a type id names, when the type belongs to this dialect.
    pub fn from_type(node_type: NodeType) -> Option<Self> {
        if node_type.dialect != DialectId::VMDK {
            return None;
        }

        Some(match node_type.type_id {
            0x01 => Self::Image,
            0x02 => Self::Header,
            0x03 => Self::Descriptor,
            0x04 => Self::Extent,
            0x05 => Self::GrainTable,
            0x06 => Self::Grain,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::VmdkNode;
    use crate::{DialectId, NodeType};

    const ALL: [VmdkNode; 6] = [
        VmdkNode::Image,
        VmdkNode::Header,
        VmdkNode::Descriptor,
        VmdkNode::Extent,
        VmdkNode::GrainTable,
        VmdkNode::Grain,
    ];

    #[test]
    fn kinds_round_trip_through_their_type_ids() {
        for kind in ALL {
            let node_type = kind.node_type();
            assert_eq!(node_type.dialect, DialectId::VMDK);
            assert_eq!(VmdkNode::from_type(node_type), Some(kind), "{kind:?}");
        }
    }

    #[test]
    fn names_round_trip_and_foreign_types_are_refused() {
        for kind in ALL {
            assert_eq!(VmdkNode::from_name(kind.name()), Some(kind), "{kind:?}");
        }
        assert_eq!(
            VmdkNode::from_type(NodeType::dialect(DialectId::VMDK, 0x7F)),
            None
        );
        assert_eq!(
            VmdkNode::from_type(NodeType::dialect(DialectId::VDI, 0x01)),
            None
        );
    }
}
