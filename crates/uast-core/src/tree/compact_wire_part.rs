use std::fmt;

use serde::Deserialize;
use serde::de::{self, Deserializer, SeqAccess, Visitor};

use super::compact_wire_node::CompactWireNode;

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

/// Tells an integer from a list without buffering the list.
struct PartVisitor;

impl<'de> Visitor<'de> for PartVisitor {
    type Value = CompactWirePart;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("an integer or a list of child nodes")
    }

    fn visit_i64<E: de::Error>(self, v: i64) -> Result<CompactWirePart, E> {
        Ok(CompactWirePart::Int(v))
    }

    fn visit_u64<E: de::Error>(self, v: u64) -> Result<CompactWirePart, E> {
        i64::try_from(v)
            .map(CompactWirePart::Int)
            .map_err(|_| E::custom(format!("{v} is out of range")))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<CompactWirePart, A::Error> {
        let mut children = Vec::new();
        while let Some(child) = seq.next_element::<CompactWireNode>()? {
            children.push(child);
        }
        Ok(CompactWirePart::Children(children))
    }
}
