//! Building lossless trees over a text from the spans a parser reports.

use uast_core::{
    AttributeValue, NodeId, NodeType, SourceLanguage, Span, TokenKind, Tree, TreeBuilder,
};

use crate::role::Role;

/// The span `start..end`.
pub(crate) fn span(start: usize, end: usize) -> Span {
    Span::new(start as u64, end as u64).expect("offsets come from one text in order")
}

/// A `Token` leaf over `text[start..end]`, classed by its text.
pub(crate) fn token(
    builder: &mut TreeBuilder,
    text: &str,
    start: usize,
    end: usize,
) -> Option<NodeId> {
    leaf(builder, text, start, end, None)
}

/// A `Token` leaf over `text[start..end]`, classed by its text, with the
/// `role` the parser named.
pub(crate) fn role_token(
    builder: &mut TreeBuilder,
    text: &str,
    start: usize,
    end: usize,
    role: impl Role,
) -> Option<NodeId> {
    leaf(builder, text, start, end, Some(role.as_str()))
}

fn leaf(
    builder: &mut TreeBuilder,
    text: &str,
    start: usize,
    end: usize,
    role: Option<&'static str>,
) -> Option<NodeId> {
    let mut attributes = vec![(
        "kind".to_string(),
        AttributeValue::Text(TokenKind::of_text(&text[start..end]).as_str().to_string()),
    )];
    if let Some(role) = role {
        attributes.push(("role".to_string(), AttributeValue::Text(role.to_string())));
    }
    builder
        .push_leaf(NodeType::TOKEN, span(start, end), attributes)
        .ok()
}

/// A `Group` with `role` over `start..end`, holding `parts` (each already
/// pushed, with its span, in order) and a token for every gap between them.
pub(crate) fn group(
    builder: &mut TreeBuilder,
    text: &str,
    start: usize,
    end: usize,
    role: impl Role,
    parts: &[(usize, usize, NodeId)],
) -> Option<NodeId> {
    let mut children = Vec::with_capacity(parts.len() * 2 + 1);
    let mut at = start;
    for &(part_start, part_end, id) in parts {
        if part_start < at || part_end > end {
            return None;
        }
        if part_start > at {
            children.push(token(builder, text, at, part_start)?);
        }
        children.push(id);
        at = part_end;
    }
    if at < end {
        children.push(token(builder, text, at, end)?);
    }
    builder
        .push(
            NodeType::GROUP,
            span(start, end),
            vec![(
                "role".to_string(),
                AttributeValue::Text(role.as_str().to_string()),
            )],
            &children,
        )
        .ok()
}

/// The finished tree with `body` under a root naming `language`.
pub(crate) fn finish(
    mut builder: TreeBuilder,
    body: NodeId,
    text: &str,
    language: &SourceLanguage,
) -> Option<Tree> {
    let root = builder
        .push(
            NodeType::ROOT,
            span(0, text.len()),
            vec![(
                "language".to_string(),
                AttributeValue::Text(language.to_string()),
            )],
            &[body],
        )
        .ok()?;
    builder.finish(root).ok()
}

/// The `code:<name>` language for a listed grammar.
pub(crate) fn grammar(name: &str) -> SourceLanguage {
    format!("code:{name}")
        .parse()
        .expect("the grammar is in the registry")
}

/// `tree` read from `text`, with a token for every byte its parser left
/// between children (the `{`, `,` and white space a JSON reader keeps only as
/// spans), so its leaves cover the text exactly. `None` when its spans
/// overlap or leave the text.
pub(crate) fn fill(tree: &Tree, text: &str) -> Option<Tree> {
    let mut builder = TreeBuilder::new();
    let body = copy(&mut builder, tree, tree.body()?, text)?;
    let root = tree.node(tree.root());
    let root = builder
        .push(NodeType::ROOT, root.span, root.attributes.clone(), &[body])
        .ok()?;
    builder.finish(root).ok()
}

fn copy(builder: &mut TreeBuilder, tree: &Tree, id: NodeId, text: &str) -> Option<NodeId> {
    let node = tree.node(id);
    let (start, end) = (node.span.start as usize, node.span.end as usize);
    if end > text.len() {
        return None;
    }
    if node.children.is_empty() {
        return builder
            .push(node.node_type, node.span, node.attributes.clone(), &[])
            .ok();
    }
    let mut children = Vec::with_capacity(node.children.len() * 2 + 1);
    let mut at = start;
    for &child in &node.children {
        let span = tree.node(child).span;
        let (child_start, child_end) = (span.start as usize, span.end as usize);
        if child_start < at {
            return None;
        }
        if child_start > at {
            children.push(token(builder, text, at, child_start)?);
        }
        children.push(stacker::maybe_grow(64 * 1024, 1024 * 1024, || {
            copy(builder, tree, child, text)
        })?);
        at = at.max(child_end);
    }
    if at < end {
        children.push(token(builder, text, at, end)?);
    }
    builder
        .push(
            node.node_type,
            node.span,
            node.attributes.clone(),
            &children,
        )
        .ok()
}
