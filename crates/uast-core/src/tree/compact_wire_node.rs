use std::fmt;

use serde::de::{self, Deserializer, SeqAccess, Visitor};
use serde::ser::Serializer;
use serde::{Deserialize, Serialize};

use super::CompactNode;
use super::compact_wire_part::CompactWirePart;
use super::compact_written_node::CompactWrittenNode;

/// The `root` of a [`CompactTree`](super::CompactTree)'s JSON, in either
/// direction: the flat view about to be written, or the nested arrays read
/// back, not yet resolved against the tables.
pub(crate) enum CompactWireNode {
    /// The view to write: its nodes, each node's shape number, and the
    /// position just past each node's subtree.
    Out {
        nodes: Vec<CompactNode>,
        shapes: Vec<u32>,
        ends: Vec<usize>,
    },
    /// A node as read: `[shape, gap?, length]` and its children.
    In {
        ints: Vec<i64>,
        children: Vec<CompactWireNode>,
    },
}

impl Serialize for CompactWireNode {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Out {
                nodes,
                shapes,
                ends,
            } if !nodes.is_empty() => CompactWrittenNode {
                nodes,
                shapes,
                ends,
                at: 0,
                anchor: 0,
            }
            .serialize(serializer),
            Self::Out { .. } => Err(serde::ser::Error::custom("a compact view has no root")),
            Self::In { .. } => Err(serde::ser::Error::custom(
                "a read view is written through CompactTree",
            )),
        }
    }
}

impl<'de> Deserialize<'de> for CompactWireNode {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_seq(NodeVisitor)
    }
}

/// Reads one node array: integers, then at most one list of children.
struct NodeVisitor;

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
