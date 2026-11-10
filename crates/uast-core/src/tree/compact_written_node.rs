use serde::Serialize;
use serde::ser::{SerializeSeq, Serializer};

use super::CompactNode;

/// The node at position `at` of a view being written, with its start
/// measured from `anchor`: its parent's start for a first child, else the
/// end of its previous sibling.
pub(crate) struct CompactWrittenNode<'a> {
    pub(crate) nodes: &'a [CompactNode],
    pub(crate) shapes: &'a [u32],
    pub(crate) ends: &'a [usize],
    pub(crate) at: usize,
    pub(crate) anchor: u64,
}

impl Serialize for CompactWrittenNode<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let node = &self.nodes[self.at];
        let gap = signed(node.span.start, self.anchor).map_err(serde::ser::Error::custom)?;
        // Children in order, each anchored at its predecessor's end.
        let mut children = Vec::with_capacity(node.children as usize);
        let mut at = self.at + 1;
        let mut anchor = node.span.start;
        for _ in 0..node.children {
            children.push(CompactWrittenNode {
                at,
                anchor,
                ..*self
            });
            anchor = self.nodes[at].span.end;
            at = self.ends[at];
        }
        // A leaf writes its length; a parent writes the bytes between its
        // last child's end and its own, which is usually 0 or 1.
        let last = if children.is_empty() {
            signed(node.span.end, node.span.start)
        } else {
            signed(node.span.end, anchor)
        }
        .map_err(serde::ser::Error::custom)?;
        let parts = 2 + usize::from(gap != 0) + usize::from(!children.is_empty());
        let mut seq = serializer.serialize_seq(Some(parts))?;
        seq.serialize_element(&self.shapes[self.at])?;
        if gap != 0 {
            seq.serialize_element(&gap)?;
        }
        seq.serialize_element(&last)?;
        if !children.is_empty() {
            seq.serialize_element(&children)?;
        }
        seq.end()
    }
}

/// `to - from` as a signed offset.
fn signed(to: u64, from: u64) -> Result<i64, String> {
    i64::try_from(i128::from(to) - i128::from(from))
        .map_err(|_| format!("offset {from}..{to} does not fit"))
}
