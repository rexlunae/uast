//! The shared half of the tree-sitter bridge: walking a CST into a spine.

use uast_core::{AttributeValue, Node, NodeId, NodeType, Span, Tree, TreeBuilder, Uast};

use crate::KindMapper;

/// Parses `source` with `language` into a spine tree rooted at
/// `Root { language }`, or an error message.
///
/// Rejects a CST containing error nodes, so auto-detection cannot mistake
/// arbitrary text for valid source.
pub fn parse_with<M: KindMapper>(
    language: tree_sitter::Language,
    dialect: &str,
    mapper: &M,
    source: &str,
) -> Result<Tree, String> {
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&language)
        .map_err(|e| format!("{e:?}"))?;
    let cst = parser
        .parse(source, None)
        .ok_or("tree-sitter produced no tree")?;
    let root = cst.root_node();
    if root.has_error() {
        return Err(format!("{dialect} source has syntax errors"));
    }
    spine_from_cst(root, dialect, mapper, source)
}

/// Builds a spine from an already-parsed CST root.
pub fn spine_from_cst<M: KindMapper>(
    root: tree_sitter::Node<'_>,
    dialect: &str,
    mapper: &M,
    source: &str,
) -> Result<Tree, String> {
    let total = Span::new(0, source.len() as u64).expect("ordered");
    let mut builder = TreeBuilder::new();
    let body = build(&mut builder, root, source, mapper, Some(total))?;
    let root = builder
        .push(
            NodeType::ROOT,
            total,
            vec![(
                "language".to_string(),
                AttributeValue::Text(dialect.to_string()),
            )],
            &[body],
        )
        .map_err(|_| "tree too large".to_string())?;
    builder.finish(root).map_err(|e| e.to_string())
}

/// Pushes a trivia token for `start..end`: `whitespace` when the bytes are
/// all whitespace, else `other`.
fn push_gap(
    builder: &mut TreeBuilder,
    source: &str,
    start: usize,
    end: usize,
) -> Result<NodeId, String> {
    let text = &source[start..end];
    let kind = if text.chars().all(char::is_whitespace) {
        "whitespace"
    } else {
        "other"
    };
    builder
        .push_leaf(
            NodeType::TOKEN,
            Span::new(start as u64, end as u64).expect("ordered"),
            vec![("kind".to_string(), AttributeValue::Text(kind.to_string()))],
        )
        .map_err(|_| "tree too large".to_string())
}

/// Builds spine nodes for one CST node. `span` overrides the node's own span,
/// which the root uses to cover the whole source; gaps between children
/// become trivia so the tree reconstructs the source byte for byte.
fn build<M: KindMapper>(
    builder: &mut TreeBuilder,
    cst: tree_sitter::Node<'_>,
    source: &str,
    mapper: &M,
    span: Option<Span>,
) -> Result<NodeId, String> {
    let (node_type, attrs) = mapper.map(cst, source);
    let span = span.unwrap_or_else(|| {
        Span::new(cst.byte_range().start as u64, cst.byte_range().end as u64).expect("ordered span")
    });
    let count = cst.child_count();
    if count == 0 && span.start as usize == cst.start_byte() && span.end as usize == cst.end_byte()
    {
        return builder
            .push_leaf(node_type, span, attrs)
            .map_err(|_| "tree too large".to_string());
    }
    let mut children: Vec<NodeId> = Vec::new();
    let mut pos = span.start as usize;
    for i in 0..count {
        let Some(child) = cst.child(i) else { continue };
        if child.start_byte() > pos {
            children.push(push_gap(builder, source, pos, child.start_byte())?);
        }
        children.push(build(builder, child, source, mapper, None)?);
        pos = pos.max(child.end_byte());
    }
    if (span.end as usize) > pos {
        children.push(push_gap(builder, source, pos, span.end as usize)?);
    }
    builder
        .push(node_type, span, attrs, children.as_slice())
        .map_err(|_| "tree too large".to_string())
}

/// A `Uast` envelope holding the spine, for callers that want the envelope.
pub fn as_uast<M: KindMapper>(
    language: tree_sitter::Language,
    dialect: &str,
    mapper: &M,
    source: &str,
) -> Result<Uast, String> {
    parse_with(language, dialect, mapper, source).map(Uast::from_tree)
}

/// Collects the leaf text of `tree` in pre-order, inverting the spine back to
/// its source. Exposed so a dialect can assert lossless reconstruction.
pub fn leaf_text(tree: &Tree, source: &str) -> String {
    tree.pre_order_ids()
        .into_iter()
        .map(|id: NodeId| tree.node(id))
        .filter(|n: &&Node| n.is_leaf() && !n.span.is_empty())
        .map(|n| &source[n.span.start as usize..n.span.end as usize])
        .collect()
}
