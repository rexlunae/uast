use std::fmt;

use serde::de::{self, SeqAccess, Visitor};

use super::compact_wire_node::CompactWireNode;
use super::compact_wire_part::CompactWirePart;

/// Tells an integer from a list without buffering the list.
pub(crate) struct PartVisitor;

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
