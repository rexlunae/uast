//! The node vocabulary of the qcow2 dialect (registry id 16).

use super::{DialectId, NodeType};
use serde::{Deserialize, Serialize};

/// One node kind of a qcow2 image.
///
/// The file is a header, a two-level table that maps the virtual disk onto the
/// file, a reference-count table that says which clusters are in use, and an
/// optional chain to the image this one was built from. The kinds follow those
/// parts, and a cluster's mapping is the fact the two-level table exists for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Qcow2Node {
    /// The image as a whole.
    Image,
    /// The header: version, cluster size, virtual size and the table offsets.
    Header,
    /// One level-1 entry: a range of the virtual disk and where its table is.
    Region,
    /// One level-2 entry: a cluster's state and where its bytes live.
    Cluster,
}

impl Qcow2Node {
    /// The spec name of this kind, for tooling and for the notation.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Image => "Image",
            Self::Header => "Header",
            Self::Region => "Region",
            Self::Cluster => "Cluster",
        }
    }

    /// The kind a spec name names, the inverse of [`Qcow2Node::name`].
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "Image" => Self::Image,
            "Header" => Self::Header,
            "Region" => Self::Region,
            "Cluster" => Self::Cluster,
            _ => return None,
        })
    }

    /// The (dialect, type) pair this kind serializes as (spec 0001 §4.2).
    pub const fn node_type(self) -> NodeType {
        let type_id = match self {
            Self::Image => 0x01,
            Self::Header => 0x02,
            Self::Region => 0x03,
            Self::Cluster => 0x04,
        };

        NodeType::dialect(DialectId::QCOW2, type_id)
    }

    /// The kind a type id names, when the type belongs to this dialect.
    pub fn from_type(node_type: NodeType) -> Option<Self> {
        if node_type.dialect != DialectId::QCOW2 {
            return None;
        }

        Some(match node_type.type_id {
            0x01 => Self::Image,
            0x02 => Self::Header,
            0x03 => Self::Region,
            0x04 => Self::Cluster,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::Qcow2Node;
    use crate::{DialectId, NodeType};

    const ALL: [Qcow2Node; 4] = [
        Qcow2Node::Image,
        Qcow2Node::Header,
        Qcow2Node::Region,
        Qcow2Node::Cluster,
    ];

    #[test]
    fn kinds_round_trip_through_their_type_ids() {
        for kind in ALL {
            let node_type = kind.node_type();
            assert_eq!(node_type.dialect, DialectId::QCOW2);
            assert_eq!(Qcow2Node::from_type(node_type), Some(kind), "{kind:?}");
        }
    }

    #[test]
    fn names_round_trip_and_foreign_types_are_refused() {
        for kind in ALL {
            assert_eq!(Qcow2Node::from_name(kind.name()), Some(kind), "{kind:?}");
        }
        assert_eq!(
            Qcow2Node::from_type(NodeType::dialect(DialectId::QCOW2, 0x7F)),
            None
        );
        assert_eq!(Qcow2Node::from_type(NodeType::core(0x01)), None);
    }
}
