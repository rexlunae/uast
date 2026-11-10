use std::fmt;

use serde::de::{self, SeqAccess, Visitor};

use super::compact_wire_node::CompactWireNode;
use super::compact_wire_part::CompactWirePart;

/// Reads one node array: integers, then at most one list of children.
pub(crate) struct NodeVisitor;

impl<'de> Visitor<'de> for NodeVisitor {
    type Value = CompactWireNode;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a compact node [shape, gap?, length, children?]")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<CompactWireNode, A::Error> {
        let mut ints = Vec::with_capacity(3);
        let mut children = None;
        while let Some(part) = seq.next_element::<CompactWirePart>()? {
            match part {
                _ if children.is_some() => {
                    return Err(de::Error::custom("children must come last"));
                }
                CompactWirePart::Int(i) => ints.push(i),
                CompactWirePart::Children(c) => children = Some(c),
            }
        }
        Ok(CompactWireNode::In {
            ints,
            children: children.unwrap_or_default(),
        })
    }
}
