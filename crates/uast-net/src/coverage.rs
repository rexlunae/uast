use std::ops::Range;
use uast_core::{NodeType, Tree, WireNode};

/// The byte ranges of `0..len` that no field, option, payload or token covers.
///
/// A binary unit is lossless by span rather than by token text: every byte of
/// the message is somewhere in the tree, in a field, an option, a payload or a
/// trailer. A gap is a reader that skipped bytes without saying what they
/// were, which is a bug in the reader; tests call this to find one.
pub fn uncovered(tree: &Tree, len: u64) -> Vec<Range<u64>> {
    let mut spans: Vec<Range<u64>> = tree
        .pre_order_ids()
        .into_iter()
        .map(|id| tree.node(id))
        .filter(|node| covers(node.node_type))
        .filter(|node| !node.span.is_empty())
        .map(|node| node.span.start..node.span.end)
        .collect();
    spans.sort_by_key(|span| span.start);

    let mut gaps = Vec::new();
    let mut reached = 0;
    for span in spans {
        if span.start > reached {
            gaps.push(reached..span.start.min(len));
        }
        reached = reached.max(span.end);
    }
    if reached < len {
        gaps.push(reached..len);
    }
    gaps.retain(|gap| !gap.is_empty());
    gaps
}

fn covers(node_type: NodeType) -> bool {
    node_type == NodeType::TOKEN
        || matches!(
            WireNode::from_type(node_type),
            Some(WireNode::Field | WireNode::Option | WireNode::Payload)
        )
}
