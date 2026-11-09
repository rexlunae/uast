//! A compact text form of a layout tree, for tests.

use uast_core::{AttributeValue, MathNode, NodeId, NodeType, Tree};

/// The layout under `id` as an S-expression of math nodes, leaving out tokens:
/// `(Fraction (Identifier a) (Identifier b))`. Leaves show their `value`, and
/// a structure shows its `position`, `kind` or `variant` after its name.
pub(crate) fn outline(tree: &Tree, id: NodeId) -> String {
    let node = tree.node(id);
    if node.node_type == NodeType::ERROR {
        return "(Error)".into();
    }
    let Some(kind) = MathNode::from_type(node.node_type) else {
        return format!("({:?})", node.node_type);
    };
    let attribute = |key| node.attribute(key).and_then(AttributeValue::as_text);
    let mut out = format!("({}", kind.name());
    if kind.is_leaf() {
        out.push(' ');
        out.push_str(attribute("value").unwrap_or(""));
        if let Some(variant) = attribute("variant") {
            out.push_str(&format!(":{variant}"));
        }
        if attribute("form") == Some("prefix") {
            out.push_str(":prefix");
        }
    } else {
        for key in ["position", "kind", "variant"] {
            if let Some(value) = attribute(key) {
                out.push_str(&format!(":{value}"));
            }
        }
        for &child in &node.children {
            if tree.node(child).node_type != NodeType::TOKEN {
                out.push(' ');
                out.push_str(&outline(tree, child));
            }
        }
    }
    out.push(')');
    out
}

/// The leaves of the tree in order, which for a lossless tree concatenate to
/// the source.
pub(crate) fn leaves(tree: &Tree) -> Vec<NodeId> {
    tree.pre_order_ids()
        .into_iter()
        .filter(|&id| tree.node(id).children.is_empty())
        .collect()
}

/// Checks that the leaves of `tree` concatenate to `source`.
pub(crate) fn assert_lossless(tree: &Tree, source: &str) {
    let mut rebuilt = String::new();
    for id in leaves(tree) {
        let span = tree.node(id).span;
        rebuilt.push_str(&source[span.start as usize..span.end as usize]);
    }
    assert_eq!(rebuilt, source, "leaves of {source:?}");
}

/// The outline of a formula's content: its one structural child, or a
/// bracketed list of several.
pub(crate) fn shape_of(tree: &Tree) -> String {
    let formula = tree.body().expect("formula");
    let children: Vec<_> = tree
        .node(formula)
        .children
        .iter()
        .copied()
        .filter(|&id| tree.node(id).node_type != NodeType::TOKEN)
        .collect();
    match children.as_slice() {
        [one] => outline(tree, *one),
        many => {
            let inner: Vec<_> = many.iter().map(|&id| outline(tree, id)).collect();
            format!("[{}]", inner.join(" "))
        }
    }
}
