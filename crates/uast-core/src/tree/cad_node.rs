//! The node vocabulary of the cad dialect.

use super::{DialectId, NodeType};
use serde::{Deserialize, Serialize};

/// One node kind of an exact CAD or BIM exchange file.
///
/// A STEP file (ISO 10303-21, which IFC also uses) is a graph of numbered
/// instances, `#12 = CARTESIAN_POINT('',(0.,0.,1.));`, whose parameters refer
/// to other instances by number. Every byte is in one core `Token`, and each
/// `#12` reference token carries the `instance` it names and, when the file
/// declares it, a `target` that is the `Instance` node. The schema the file
/// names (AP203, AP214, AP242, IFC2X3, IFC4) is the version in the root's
/// `language`, such as `code:step@ap214`. The geometry an instance describes
/// is read as an entity and its parameters, not evaluated.
///
/// An IGES file is read by its fixed 80-column lines: each `Line` keeps its
/// data columns, section letter and sequence number as tokens, two
/// directory lines form one `Entry`, and the global section's parameters are
/// read into the document beside the tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CadNode {
    /// One exchange file, from `ISO-10303-21;` to `END-ISO-10303-21;`, or a whole IGES file.
    Exchange,
    /// A section: STEP's `HEADER`, `DATA`, `ANCHOR`, `REFERENCE` or `SIGNATURE`, or IGES's start, global, directory, parameter or terminate lines. Carries `keyword`.
    Section,
    /// A STEP instance, `#12 = …;`. Carries `instance`, and `entity` when it is a simple instance of one entity.
    Instance,
    /// An entity name with its parameter list: a header entity, a simple instance's value, or one part of a complex instance. Carries `entity`.
    Record,
    /// A parenthesised list of parameters.
    List,
    /// A parameter written with the type it has, `IFCLABEL('Wall')`. Carries `type`.
    Typed,
    /// One fixed 80-column IGES line. Carries `sequence`.
    Line,
    /// An IGES directory entry: two lines naming an entity's type, form and parameter data. Carries `entity_type`, `form` and `pointer_ok`.
    Entry,
}

impl CadNode {
    /// Every kind, in type-id order.
    pub const ALL: [Self; 8] = [
        Self::Exchange,
        Self::Section,
        Self::Instance,
        Self::Record,
        Self::List,
        Self::Typed,
        Self::Line,
        Self::Entry,
    ];

    /// The spec name of this kind.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Exchange => "Exchange",
            Self::Section => "Section",
            Self::Instance => "Instance",
            Self::Record => "Record",
            Self::List => "List",
            Self::Typed => "Typed",
            Self::Line => "Line",
            Self::Entry => "Entry",
        }
    }

    /// The kind a spec name names, the inverse of [`CadNode::name`].
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// The (dialect, type) pair this kind serializes as (spec 0001 §4.2).
    pub const fn node_type(self) -> NodeType {
        NodeType::dialect(DialectId::CAD, self as u8 + 1)
    }

    /// The kind a type id names, when the type belongs to this dialect.
    pub fn from_type(node_type: NodeType) -> Option<Self> {
        if node_type.dialect != DialectId::CAD {
            return None;
        }
        Self::ALL
            .into_iter()
            .find(|kind| kind.node_type().type_id == node_type.type_id)
    }
}

#[cfg(test)]
mod tests {
    use super::CadNode;
    use crate::{DialectId, NodeType};

    #[test]
    fn kinds_round_trip_through_names_and_types() {
        for kind in CadNode::ALL {
            assert_eq!(kind.node_type().dialect, DialectId::CAD);
            assert_eq!(CadNode::from_type(kind.node_type()), Some(kind));
            assert_eq!(CadNode::from_name(kind.name()), Some(kind));
        }
        assert_eq!(CadNode::Exchange.node_type().type_id, 0x01);
        assert_eq!(CadNode::Entry.node_type().type_id, 0x08);
        assert_eq!(DialectId::CAD.name(), Some("cad"));
        assert_eq!(
            CadNode::from_type(NodeType::dialect(DialectId::MODEL, 0x01)),
            None
        );
    }
}
