//! The shared half of the tree-sitter bridge: walking a CST into a spine.

use uast_core::{
    AttributeKey, AttributeValue, Node, NodeId, NodeType, SourceLanguage, Span, TokenKind, Tree,
    TreeBuilder, Uast, is_leaf_only,
};

use crate::{ContentReader, KindMapper, ParseLimits, contents};

/// Parses `source` with `language` into a spine tree rooted at
/// `Root { language }`, or an error message.
///
/// Rejects a CST containing error nodes, so auto-detection cannot mistake
/// arbitrary text for valid source.
pub fn parse_with<M: KindMapper>(
    language: tree_sitter::Language,
    dialect: &SourceLanguage,
    mapper: &M,
    source: &str,
) -> Result<Tree, String> {
    parse_with_limits(language, dialect, mapper, source, ParseLimits::default())
}

/// Parses `source` like [`parse_with`], and also reads the language inside
/// every string literal, docstring and comment with `reader` (spec 0001
/// §4.3): a string holding SQL becomes the SQL's subtree, a comment its
/// prose. Escape sequences are decoded before reading and comment markers set
/// aside, and the subtree is placed over the text as written, so the tree
/// still reconstructs `source` byte for byte. A run the reader declines stays
/// as the grammar gave it.
///
/// Reading is opt-in because it multiplies the nodes of a comment-heavy
/// file; a caller that only needs the program's structure uses
/// [`parse_with`].
pub fn parse_with_contents<M: KindMapper>(
    language: tree_sitter::Language,
    dialect: &SourceLanguage,
    mapper: &M,
    reader: &dyn ContentReader,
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
        // `parse_with` reports where the syntax error is.
        return parse_with(language, dialect, mapper, source);
    }
    preflight(root, source, ParseLimits::default())?;
    build_spine_reading(root, dialect, mapper, Some(reader), source)
}

/// Parses with explicit budgets. Error messages include source positions.
pub fn parse_with_limits<M: KindMapper>(
    language: tree_sitter::Language,
    dialect: &SourceLanguage,
    mapper: &M,
    source: &str,
    limits: ParseLimits,
) -> Result<Tree, String> {
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&language)
        .map_err(|e| format!("{e:?}"))?;
    let cst = parser
        .parse(source, None)
        .ok_or("tree-sitter produced no tree")?;
    let root = cst.root_node();
    preflight(root, source, limits)?;
    if root.has_error() {
        let mut cursor = root.walk();
        loop {
            let node = cursor.node();
            if node.is_error() || node.is_missing() {
                let point = node.start_position();
                return Err(format!(
                    "{dialect} syntax error at line {}, column {}, byte {}: {} {}",
                    point.row + 1,
                    point.column + 1,
                    node.start_byte(),
                    if node.is_missing() {
                        "missing"
                    } else {
                        "unexpected"
                    },
                    node.kind()
                ));
            }
            if cursor.goto_first_child() {
                continue;
            }
            loop {
                if cursor.goto_next_sibling() {
                    break;
                }
                if !cursor.goto_parent() {
                    return Err(format!("{dialect} source has syntax errors"));
                }
            }
        }
    }
    build_spine(root, dialect, mapper, source)
}

/// Builds a spine from an already-parsed CST root.
///
/// The `source` must be the text that produced `root`: spans are taken from
/// the CST's byte offsets, and slicing a shorter string would panic. This
/// checks the length up front so a mismatch is an error rather than a panic
/// out of a `Result` API.
pub fn spine_from_cst<M: KindMapper>(
    root: tree_sitter::Node<'_>,
    dialect: &SourceLanguage,
    mapper: &M,
    source: &str,
) -> Result<Tree, String> {
    spine_from_cst_with_limits(root, dialect, mapper, source, ParseLimits::default())
}

/// Converts an existing CST with explicit resource budgets and checked UTF-8 spans.
pub fn spine_from_cst_with_limits<M: KindMapper>(
    root: tree_sitter::Node<'_>,
    dialect: &SourceLanguage,
    mapper: &M,
    source: &str,
    limits: ParseLimits,
) -> Result<Tree, String> {
    preflight(root, source, limits)?;
    build_spine(root, dialect, mapper, source)
}

// Iterative validation of the caller's optional budgets. Check every boundary,
// not just the total byte length.
pub(crate) fn preflight(
    root: tree_sitter::Node<'_>,
    source: &str,
    limits: ParseLimits,
) -> Result<(), String> {
    if limits.max_depth == 0 || limits.max_nodes == 0 {
        return Err("parse limits require max_nodes > 0 and max_depth > 0".into());
    }
    let mut cursor = root.walk();
    let mut depth = 1;
    let mut count = 0;
    loop {
        let node = cursor.node();
        count += 1;
        if count > limits.max_nodes {
            return Err(format!("CST exceeds node limit {}", limits.max_nodes));
        }
        if depth > limits.max_depth {
            return Err(format!(
                "CST exceeds depth limit {} at byte {}",
                limits.max_depth,
                node.start_byte()
            ));
        }
        if node.end_byte() > source.len()
            || !source.is_char_boundary(node.start_byte())
            || !source.is_char_boundary(node.end_byte())
        {
            return Err(format!(
                "CST span {}..{} does not match source UTF-8 boundaries ({} bytes)",
                node.start_byte(),
                node.end_byte(),
                source.len()
            ));
        }
        if cursor.goto_first_child() {
            depth += 1;
            continue;
        }
        loop {
            if cursor.goto_next_sibling() {
                break;
            }
            if !cursor.goto_parent() {
                return Ok(());
            }
            depth -= 1;
        }
    }
}

fn build_spine<M: KindMapper>(
    root: tree_sitter::Node<'_>,
    dialect: &SourceLanguage,
    mapper: &M,
    source: &str,
) -> Result<Tree, String> {
    build_spine_reading(root, dialect, mapper, None, source)
}

pub(crate) fn build_spine_reading<M: KindMapper>(
    root: tree_sitter::Node<'_>,
    dialect: &SourceLanguage,
    mapper: &M,
    reader: Option<&dyn ContentReader>,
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
    let walk = Walk {
        source,
        mapper,
        reader,
        dialect,
    };
    let body = walk.build(&mut builder, root, Some(total), None)?;
    let root = builder
        .push(
            NodeType::ROOT,
            total,
            vec![(
                AttributeKey::Language.into(),
                AttributeValue::Text(dialect.to_string()),
            )],
            &[body],
        )
        .map_err(|_| "tree too large".to_string())?;
    builder.finish(root).map_err(|e| e.to_string())
}

/// Pushes a trivia token for `start..end`: `whitespace` when the bytes are
/// all whitespace, else `other`.
pub(crate) fn push_gap(
    builder: &mut TreeBuilder,
    source: &str,
    start: usize,
    end: usize,
) -> Result<NodeId, String> {
    let text = &source[start..end];
    let kind = if text.chars().all(char::is_whitespace) {
        TokenKind::Whitespace
    } else {
        TokenKind::Other
    };
    builder
        .push_leaf(
            NodeType::TOKEN,
            Span::new(start as u64, end as u64).expect("ordered"),
            vec![AttributeKey::Kind.text(kind.as_str())],
        )
        .map_err(|_| "tree too large".to_string())
}

/// One walk of a CST: the source, the dialect's mapper, and the reader for
/// the languages inside its strings and comments, when one was asked for.
pub(crate) struct Walk<'a, M> {
    pub(crate) source: &'a str,
    pub(crate) mapper: &'a M,
    pub(crate) reader: Option<&'a dyn ContentReader>,
    pub(crate) dialect: &'a SourceLanguage,
}

impl<M: KindMapper> Walk<'_, M> {
    /// Builds spine nodes for one CST node. `span` overrides the node's own
    /// span, which the root uses to cover the whole source; gaps between
    /// children become trivia so the tree reconstructs the source byte for
    /// byte.
    fn build(
        &self,
        builder: &mut TreeBuilder,
        cst: tree_sitter::Node<'_>,
        span: Option<Span>,
        field: Option<&str>,
    ) -> Result<NodeId, String> {
        // Deep nesting grows the stack instead of being refused.
        stacker::maybe_grow(64 * 1024, 1024 * 1024, || {
            self.build_node(builder, cst, span, field)
        })
    }

    fn build_node(
        &self,
        builder: &mut TreeBuilder,
        cst: tree_sitter::Node<'_>,
        span: Option<Span>,
        field: Option<&str>,
    ) -> Result<NodeId, String> {
        let source = self.source;
        let emitted = self.mapper.map(cst, source).map_err(|e| e.to_string())?;
        let requested = emitted.node_type();
        let span = span.unwrap_or_else(|| {
            Span::new(cst.byte_range().start as u64, cst.byte_range().end as u64)
                .expect("ordered span")
        });
        // A mapper may name a leaf-only type for a node that still has
        // children: tree-sitter gives a quoted string its delimiters and
        // contents as children, so `"abc"` is not a leaf. Emitting `Literal`
        // there would make `Tree::check` reject the whole file, so a node with
        // children stays a `Group` that records the requested type. Devin
        // review caught the unchecked version rejecting every file containing
        // a string.
        let (node_type, mut attrs) = emitted.into_parts();
        // These are grammar facts, distinct from the mapper's semantic `role`.
        // Reserved bridge attributes are authoritative even if a mapper
        // supplied them.
        attrs.retain(|(key, _)| {
            !matches!(
                AttributeKey::parse(key),
                Some(
                    AttributeKey::SyntaxKind
                        | AttributeKey::SyntaxNamed
                        | AttributeKey::SyntaxField
                )
            )
        });
        attrs.push(AttributeKey::SyntaxKind.text(cst.kind()));
        attrs.push(AttributeKey::SyntaxNamed.flag(cst.is_named()));
        if let Some(field) = field {
            attrs.push(AttributeKey::SyntaxField.text(field));
        }
        // A comment read in its own language: its markers and the subtree of
        // its text, in place of whatever the grammar split it into.
        let read_comment = match self.reader {
            Some(reader) if contents::is_plain_comment(cst) => {
                contents::read_comment(builder, self, reader, cst, span)?
            }
            _ => None,
        };
        let count = cst.child_count();
        let has_children = count > 0 || read_comment.is_some();
        let demote = |node_type: NodeType, attrs: &mut Vec<(String, AttributeValue)>| {
            if has_children && is_leaf_only(requested) {
                attrs.push((
                    "leaf_type".to_string(),
                    AttributeValue::Text(format!("{requested:?}")),
                ));
                NodeType::GROUP
            } else {
                node_type
            }
        };
        let node_type = demote(node_type, &mut attrs);
        if let Some(children) = read_comment {
            return builder
                .push(node_type, span, attrs, children.as_slice())
                .map_err(|_| "tree too large".to_string());
        }
        if count == 0
            && span.start as usize == cst.start_byte()
            && span.end as usize == cst.end_byte()
        {
            return builder
                .push_leaf(node_type, span, attrs)
                .map_err(|_| "tree too large".to_string());
        }
        let mut children: Vec<NodeId> = Vec::new();
        let mut pos = span.start as usize;
        let mut i = 0;
        while i < count {
            let Some(child) = cst.child(i) else {
                i += 1;
                continue;
            };
            if let Some(reader) = self.reader
                && contents::is_content(child)
            {
                // The run of literal text and escapes starting here, read as
                // one decoded value.
                let mut last = i;
                while last + 1 < count && cst.child(last + 1).is_some_and(contents::is_content) {
                    last += 1;
                }
                let run_end = cst.child(last).map_or(child.end_byte(), |c| c.end_byte());
                if let Some(read) =
                    contents::read_run(builder, self, reader, cst, child.start_byte(), run_end)?
                {
                    if child.start_byte() > pos {
                        children.push(push_gap(builder, source, pos, child.start_byte())?);
                    }
                    children.push(read);
                    pos = pos.max(run_end);
                    i = last + 1;
                    continue;
                }
            }
            if child.start_byte() > pos {
                children.push(push_gap(builder, source, pos, child.start_byte())?);
            }
            children.push(self.build(builder, child, None, cst.field_name_for_child(i))?);
            pos = pos.max(child.end_byte());
            i += 1;
        }
        if (span.end as usize) > pos {
            children.push(push_gap(builder, source, pos, span.end as usize)?);
        }
        builder
            .push(node_type, span, attrs, children.as_slice())
            .map_err(|_| "tree too large".to_string())
    }
}

/// A `Uast` envelope holding the spine, for callers that want the envelope.
pub fn as_uast<M: KindMapper>(
    language: tree_sitter::Language,
    dialect: &SourceLanguage,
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
    use uast_core::SourceLanguage;

    #[test]
    fn a_string_literal_does_not_break_the_tree() {
        // Devin review: tree-sitter gives a quoted string children, so mapping
        // it to the leaf-only Literal type made Tree::check reject the file.
        let source = "let s = \"hello\";\n";
        let tree = parse_with(
            rust_language(),
            &SourceLanguage::RUST,
            &RustKindMapper,
            source,
        )
        .expect("parses");
        tree.check()
            .expect("a string literal keeps the tree well formed");
        assert_eq!(leaf_text(&tree, source), source, "still lossless");
    }

    #[test]
    fn a_demoted_leaf_records_the_type_it_wanted() {
        let source = "let s = \"hi\";\n";
        let tree = parse_with(
            rust_language(),
            &SourceLanguage::RUST,
            &RustKindMapper,
            source,
        )
        .expect("parses");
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
        let result = spine_from_cst(
            cst.root_node(),
            &SourceLanguage::RUST,
            &RustKindMapper,
            "fn",
        );
        assert!(result.is_err(), "a mismatched source must not panic");
    }
}

#[cfg(test)]
mod contract_tests {
    use crate::KindMapper;
    use uast_core::{Emitted, LiteralKind, MappingError, NodeType, SourceLanguage, literal};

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
        let tree = super::parse_with(
            crate::rust::language(),
            &SourceLanguage::RUST,
            &Sloppy,
            "fn demo() {}\n",
        )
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

#[cfg(test)]
mod syntax_metadata_tests {
    #[test]
    fn preserves_grammar_fields_without_changing_lossless_text() {
        let source = "fn demo(x: i32) -> i32 { x + 1 }";
        let uast_core::Uast::Tree(tree) = crate::parse_rust(source).unwrap() else {
            panic!("expected tree")
        };
        assert_eq!(crate::leaf_text(&tree, source), source);
        let fields: Vec<_> = tree
            .pre_order_ids()
            .into_iter()
            .filter_map(|id| {
                let node = tree.node(id);
                node.attribute(uast_core::AttributeKey::SyntaxField)
                    .and_then(|v| v.as_text())
                    .map(|field| {
                        (
                            field.to_string(),
                            source[node.span.start as usize..node.span.end as usize].to_string(),
                        )
                    })
            })
            .collect();
        assert!(fields.contains(&("name".into(), "demo".into())));
        assert!(fields.contains(&("left".into(), "x".into())));
        assert!(fields.contains(&("right".into(), "1".into())));
    }
}

#[cfg(test)]
mod limits_tests {
    use super::*;
    #[test]
    fn syntax_errors_include_location() {
        let error = parse_with(
            crate::rust_language(),
            &SourceLanguage::RUST,
            &crate::RustKindMapper,
            "fn main( {",
        )
        .unwrap_err();
        assert!(error.contains("line 1"), "{error}");
        assert!(error.contains("byte"), "{error}");
    }
    #[test]
    fn deep_nesting_parses_and_explicit_budgets_fail_as_results() {
        let source = format!(
            "fn main() {{ let x = {}1{}; }}",
            "(".repeat(5000),
            ")".repeat(5000)
        );
        let tree = parse_with(
            crate::rust_language(),
            &SourceLanguage::RUST,
            &crate::RustKindMapper,
            &source,
        )
        .unwrap();
        assert_eq!(leaf_text(&tree, &source), source);
        let error = parse_with_limits(
            crate::rust_language(),
            &SourceLanguage::RUST,
            &crate::RustKindMapper,
            &source,
            ParseLimits {
                max_nodes: usize::MAX,
                max_depth: 256,
            },
        )
        .unwrap_err();
        assert!(error.contains("depth limit"), "{error}");
        let error = parse_with_limits(
            crate::rust_language(),
            &SourceLanguage::RUST,
            &crate::RustKindMapper,
            "fn main() {}",
            ParseLimits {
                max_nodes: 2,
                max_depth: 256,
            },
        )
        .unwrap_err();
        assert!(error.contains("node limit"));
    }
    #[test]
    fn same_length_but_mismatched_unicode_source_never_panics() {
        let mut parser = tree_sitter::Parser::new();
        parser.set_language(&crate::rust_language()).unwrap();
        let source = "fn a() {}";
        let cst = parser.parse(source, None).unwrap();
        // The identifier ends at byte 4, inside the replacement's two-byte scalar.
        let replacement = "fn é) {}";
        assert_eq!(source.len(), replacement.len());
        let result = spine_from_cst(
            cst.root_node(),
            &SourceLanguage::RUST,
            &crate::RustKindMapper,
            replacement,
        );
        assert!(result.unwrap_err().contains("UTF-8"));
    }
}
