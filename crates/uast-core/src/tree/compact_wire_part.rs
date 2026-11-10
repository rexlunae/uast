use serde::Deserialize;
use serde::de::Deserializer;

use super::compact_wire_node::CompactWireNode;
use super::compact_wire_part_visitor::PartVisitor;

/// One element of a node array being read: an integer, or the list of the
/// node's children.
pub(crate) enum CompactWirePart {
    Int(i64),
    Children(Vec<CompactWireNode>),
}

impl<'de> Deserialize<'de> for CompactWirePart {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(PartVisitor)
    }
}
