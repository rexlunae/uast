//! What the readers' tests share.

use uast_core::{AttributeValue, ModelNode, NodeId, NodeType, Tree};

pub(crate) fn kinds(tree: &Tree, kind: ModelNode) -> Vec<NodeId> {
    tree.pre_order_ids()
        .into_iter()
        .filter(|&id| ModelNode::from_type(tree.node(id).node_type) == Some(kind))
        .collect()
}

pub(crate) fn text<'a>(tree: &'a Tree, id: NodeId, key: &str) -> Option<&'a str> {
    tree.node(id)
        .attribute(key)
        .and_then(AttributeValue::as_text)
}

/// The tokens, in order, spell the document: re-typing loses nothing.
pub(crate) fn assert_lossless(source: &str, tree: &Tree) {
    tree.check().unwrap();
    let mut rebuilt = String::new();
    for id in tree.pre_order_ids() {
        let node = tree.node(id);
        if node.node_type == NodeType::TOKEN {
            rebuilt.push_str(&source[node.span.start as usize..node.span.end as usize]);
        }
    }
    assert_eq!(rebuilt, source);
}
