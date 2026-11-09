//! The node vocabulary of the object dialect (registry id 31).

use super::{DialectId, NodeType};
use serde::{Deserialize, Serialize};

/// One node kind of an object file: an executable, a shared library, a relocatable
/// object, or an archive of them, in ELF, PE/COFF, Mach-O or XCOFF.
///
/// The formats differ in layout but agree on what they hold: a header that names the
/// processor, sections of code and data placed at addresses, segments that say how to
/// load them, symbols that name addresses, and relocations that a linker fills in.
/// One vocabulary serves them all, and which format a node is in is its `language`
/// attribute (`code:elf`, `code:pe`, `code:mach-o`), as the wire dialect does for
/// protocols. A section of code opens a [`machine`](crate::MachineNode) `Program`
/// holding its decoded instructions, so the code reads like any other machine code.
///
/// A node spans the bytes it was read from where those are one range: the header,
/// a section's contents, a member of an archive. Facts with no range of their own
/// (a segment, a symbol, a relocation) carry an empty span and their attributes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ObjectNode {
    /// One object file: its format, kind, processor, byte order and entry point.
    Image,
    /// The file header and the tables it introduces.
    Header,
    /// A loadable segment: a range of the file mapped at an address with permissions.
    Segment,
    /// A section: a named run of code or data, placed at an address.
    Section,
    /// A symbol: a name bound to an address, with its kind and visibility.
    Symbol,
    /// A relocation: a place in a section that a linker or loader fills in.
    Relocation,
    /// A collection of images: a static library (`ar`) or a universal binary.
    Archive,
    /// One entry of an archive, holding one image.
    Member,
}

impl ObjectNode {
    /// Every kind, in type-id order.
    pub const ALL: [Self; 8] = [
        Self::Image,
        Self::Header,
        Self::Segment,
        Self::Section,
        Self::Symbol,
        Self::Relocation,
        Self::Archive,
        Self::Member,
    ];

    /// The spec name of this kind, for tooling and for the notation.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Image => "Image",
            Self::Header => "Header",
            Self::Segment => "Segment",
            Self::Section => "Section",
            Self::Symbol => "Symbol",
            Self::Relocation => "Relocation",
            Self::Archive => "Archive",
            Self::Member => "Member",
        }
    }

    /// The kind a spec name names, the inverse of [`ObjectNode::name`].
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// The (dialect, type) pair this kind serializes as (spec 0001 §4.2).
    pub const fn node_type(self) -> NodeType {
        let type_id = match self {
            Self::Image => 0x01,
            Self::Header => 0x02,
            Self::Segment => 0x03,
            Self::Section => 0x04,
            Self::Symbol => 0x05,
            Self::Relocation => 0x06,
            Self::Archive => 0x07,
            Self::Member => 0x08,
        };
        NodeType::dialect(DialectId::OBJECT, type_id)
    }

    /// The kind a type id names, when the type belongs to this dialect.
    pub fn from_type(node_type: NodeType) -> Option<Self> {
        if node_type.dialect != DialectId::OBJECT {
            return None;
        }
        Self::ALL
            .into_iter()
            .find(|kind| kind.node_type().type_id == node_type.type_id)
    }
}

#[cfg(test)]
mod tests {
    use super::ObjectNode;
    use crate::{DialectId, NodeType};

    #[test]
    fn kinds_round_trip_through_their_type_ids_and_names() {
        for (index, kind) in ObjectNode::ALL.into_iter().enumerate() {
            let node_type = kind.node_type();
            assert_eq!(node_type.dialect, DialectId::OBJECT);
            assert_eq!(usize::from(node_type.type_id), index + 1, "ids are dense");
            assert_eq!(ObjectNode::from_type(node_type), Some(kind), "{kind:?}");
            assert_eq!(ObjectNode::from_name(kind.name()), Some(kind), "{kind:?}");
        }
    }

    #[test]
    fn foreign_types_are_refused() {
        assert_eq!(
            ObjectNode::from_type(NodeType::dialect(DialectId::OBJECT, 0x7F)),
            None
        );
        assert_eq!(ObjectNode::from_type(NodeType::core(0x01)), None);
        assert_eq!(ObjectNode::from_name("Program"), None);
    }
}
