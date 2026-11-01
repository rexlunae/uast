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
///
/// The `source` must be the text that produced `root`: spans are taken from
/// the CST's byte offsets, and slicing a shorter string would panic. This
/// checks the length up front so a mismatch is an error rather than a panic
/// out of a `Result` API.
pub fn spine_from_cst<M: KindMapper>(
    root: tree_sitter::Node<'_>,
    dialect: &str,
    mapper: &M,
    source: &str,
) -> Result<Tree, String> {
    if root.end_byte() > source.len() {
        return Err(format!(
            "CST covers {} bytes but the source is {}; the source does not match the tree",
            root.end_byte(),
            source.len()
        ));
    }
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
    let emitted = mapper.map(cst, source).map_err(|e| e.to_string())?;
    let requested = emitted.node_type();
    let span = span.unwrap_or_else(|| {
        Span::new(cst.byte_range().start as u64, cst.byte_range().end as u64).expect("ordered span")
    });
    let count = cst.child_count();
    // A mapper may name a leaf-only type for a node that still has children:
    // tree-sitter gives a quoted string its delimiters and contents as
    // children, so `"abc"` is not a leaf. Emitting `Literal` there would make
    // `Tree::check` reject the whole file, so a node with children stays a
    // `Group` that records the requested type. Devin review caught the
    // unchecked version rejecting every file containing a string.
    let (node_type, mut attrs) = emitted.into_parts();
    let node_type = if count > 0 && is_leaf_only(requested) {
        attrs.push((
            "leaf_type".to_string(),
            AttributeValue::Text(format!("{requested:?}")),
        ));
        NodeType::GROUP
    } else {
        node_type
    };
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

/// Whether `node_type` is one of the spine's leaf-only types.
///
/// Mirrors [`uast_core`]'s rule; a node of one of these types may not have
/// children, so the bridge demotes a node that has them to a `Group`.
fn is_leaf_only(node_type: NodeType) -> bool {
    matches!(
        node_type,
        NodeType::TOKEN
            | NodeType::HOLE
            | NodeType::DISCOURSE_MARKER
            | NodeType::STRING
            | NodeType::NUMBER
            | NodeType::BOOLEAN
            | NodeType::NULL
            | NodeType::NAME
            | NodeType::LITERAL
            | NodeType::PARAMETER
            | NodeType::IMPORT
    )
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

#[cfg(test)]
mod tests {
    use super::{leaf_text, parse_with, spine_from_cst};
    use crate::rust::{RustKindMapper, language as rust_language};

    #[test]
    fn a_string_literal_does_not_break_the_tree() {
        // Devin review: tree-sitter gives a quoted string children, so mapping
        // it to the leaf-only Literal type made Tree::check reject the file.
        let source = "let s = \"hello\";\n";
        let tree = parse_with(rust_language(), "rust", &RustKindMapper, source).expect("parses");
        tree.check()
            .expect("a string literal keeps the tree well formed");
        assert_eq!(leaf_text(&tree, source), source, "still lossless");
    }

    #[test]
    fn a_demoted_leaf_records_the_type_it_wanted() {
        let source = "let s = \"hi\";\n";
        let tree = parse_with(rust_language(), "rust", &RustKindMapper, source).expect("parses");
        let demoted = tree.pre_order_ids().into_iter().any(|id| {
            let node = tree.node(id);
            node.attributes.iter().any(|(k, _)| k == "leaf_type")
        });
        assert!(demoted, "the requested leaf type is recorded");
    }

    #[test]
    fn a_source_shorter_than_the_cst_is_an_error_not_a_panic() {
        let mut parser = tree_sitter::Parser::new();
        parser.set_language(&rust_language()).unwrap();
        let cst = parser.parse("fn demo() {}\n", None).unwrap();
        let result = spine_from_cst(cst.root_node(), "rust", &RustKindMapper, "fn");
        assert!(result.is_err(), "a mismatched source must not panic");
    }
}

#[cfg(test)]
mod contract_tests {
    use crate::KindMapper;
    use uast_core::{Emitted, LiteralKind, MappingError, NodeType, literal};

    /// A dialect that breaks the contract on purpose: it names a leaf-only
    /// type for a node that always has children.
    struct Sloppy;

    impl KindMapper for Sloppy {
        fn map(
            &self,
            _node: tree_sitter::Node<'_>,
            _source: &str,
        ) -> Result<Emitted, MappingError> {
            literal(LiteralKind::String)
        }
    }

    #[test]
    fn a_wrong_leaf_mapping_still_produces_a_valid_tree() {
        // The mapper names Literal for the root, which has children. The
        // bridge demotes it, so the tree is well formed rather than rejected.
        let tree = super::parse_with(crate::rust::language(), "rust", &Sloppy, "fn demo() {}\n")
            .expect("parses");
        tree.check().expect("demotion keeps the tree well formed");
        assert_eq!(tree.node(tree.root()).children.len(), 1);
    }

    #[test]
    fn the_mapper_can_refuse_a_mapping() {
        // Emitted construction is where the vocabulary is checked, so a
        // dialect that tries to be structural-with-a-leaf-type is refused at
        // the point of mapping rather than later in Tree::check.
        assert!(uast_core::structural(NodeType::LITERAL, Vec::new()).is_err());
    }
}
