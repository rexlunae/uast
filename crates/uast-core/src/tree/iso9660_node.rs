//! The node vocabulary of the ISO 9660 dialect (registry id 15).

use super::{DialectId, NodeType};
use serde::{Deserialize, Serialize};

/// One node kind of an ISO 9660 image.
///
/// The image is a set of 2048-byte sectors: the volume descriptors from sector
/// 16 say what the disc is, the path table indexes its directories, and the
/// directory records name its files. The kinds follow those four parts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Iso9660Node {
    /// The image as a whole.
    Image,
    /// One volume descriptor: primary, Joliet or the terminator.
    Volume,
    /// One directory record: a file or a directory.
    Entry,
}

impl Iso9660Node {
    /// The spec name of this kind, for tooling and for the notation.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Image => "Image",
            Self::Volume => "Volume",
            Self::Entry => "Entry",
        }
    }

    /// The kind a spec name names, the inverse of [`Iso9660Node::name`].
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "Image" => Self::Image,
            "Volume" => Self::Volume,
            "Entry" => Self::Entry,
            _ => return None,
        })
    }

    /// The (dialect, type) pair this kind serializes as (spec 0001 §4.2).
    pub const fn node_type(self) -> NodeType {
        let type_id = match self {
            Self::Image => 0x01,
            Self::Volume => 0x02,
            Self::Entry => 0x03,
        };

        NodeType::dialect(DialectId::ISO9660, type_id)
    }

    /// The kind a type id names, when the type belongs to this dialect.
    pub fn from_type(node_type: NodeType) -> Option<Self> {
        if node_type.dialect != DialectId::ISO9660 {
            return None;
        }

        Some(match node_type.type_id {
            0x01 => Self::Image,
            0x02 => Self::Volume,
            0x03 => Self::Entry,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::Iso9660Node;
    use crate::{DialectId, NodeType};

    const ALL: [Iso9660Node; 3] = [Iso9660Node::Image, Iso9660Node::Volume, Iso9660Node::Entry];

    #[test]
    fn kinds_round_trip_through_their_type_ids() {
        for kind in ALL {
            let node_type = kind.node_type();
            assert_eq!(node_type.dialect, DialectId::ISO9660);
            assert_eq!(Iso9660Node::from_type(node_type), Some(kind), "{kind:?}");
        }
    }

    #[test]
    fn names_round_trip_and_foreign_types_are_refused() {
        for kind in ALL {
            assert_eq!(Iso9660Node::from_name(kind.name()), Some(kind), "{kind:?}");
        }
        assert_eq!(
            Iso9660Node::from_type(NodeType::dialect(DialectId::ISO9660, 0x7F)),
            None
        );
        assert_eq!(Iso9660Node::from_type(NodeType::core(0x01)), None);
    }
}
