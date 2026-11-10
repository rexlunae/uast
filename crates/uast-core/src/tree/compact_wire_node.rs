use serde::de::Deserializer;
use serde::ser::Serializer;
use serde::{Deserialize, Serialize};

use super::CompactNode;
use super::compact_wire_node_visitor::NodeVisitor;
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
