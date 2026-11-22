//! YAML dialect over tree-sitter, exercised through the shared bridge.
//!
//! YAML is a block-structured language before it is a data model: a document
//! is a tree of indented block mappings and sequences, with flow (`{a: 1}`)
//! as the shorthand inside it. This reads the whole language, so a
//! `.github/workflows/*.yml` file is YAML rather than a syntax error — which
//! is what an earlier flow-only reader in another repository could not do.
//!
//! Node kinds are the grammar's own. Nothing is coerced into the data
//! vocabulary here: a `block_mapping_pair` is a pair of a key and a value,
//! and reading it as an `Object` would be an interpretation the syntax does
//! not state.

use crate::KindMapper;
use crate::kind_mapper::{comment, group, literal, name, token_attributes};
use uast_core::SourceLanguage;
use uast_core::{Emitted, LiteralKind, MappingError, NodeType, structural};

/// Maps tree-sitter YAML node kinds onto spine node kinds.
#[derive(Debug, Default, Clone, Copy)]
pub struct YamlKindMapper;

impl KindMapper for YamlKindMapper {
    fn map(&self, node: tree_sitter::Node<'_>, source: &str) -> Result<Emitted, MappingError> {
        let kind = node.kind();
        match kind {
            "stream" => structural(NodeType::MODULE, Vec::new()),
            "block_scalar" => literal(LiteralKind::String),
            "integer" | "float" => literal(LiteralKind::Number),
            "boolean" => literal(LiteralKind::Boolean),
            "null" => literal(LiteralKind::None),
            "comment" if node.child_count() == 0 => comment(),
            // Anchors and aliases name things, as an identifier does.
            "anchor_name" | "alias_name" => {
                name(node.utf8_text(source.as_bytes()).unwrap_or("").to_string())
            }
            _ if !node.is_named() && node.child_count() == 0 => token_attributes(kind),
            _ => group(kind),
        }
    }
}

/// The tree-sitter YAML grammar.
pub fn language() -> tree_sitter::Language {
    tree_sitter_yaml::LANGUAGE.into()
}

/// Parses `source` as YAML into a spine rooted at
/// `Root { language: "code:yaml" }`.
pub fn parse_yaml(source: &str) -> Result<uast_core::Uast, String> {
    crate::as_uast(language(), &SourceLanguage::YAML, &YamlKindMapper, source)
}

#[cfg(test)]
mod tests {
    use super::parse_yaml;
    use crate::leaf_text;
    use uast_core::{LanguageBearing, NodeType, SourceLanguage, Uast};

    fn tree_of(source: &str) -> uast_core::Tree {
        match parse_yaml(source).expect("the document parses") {
            Uast::Tree(tree) => tree,
            other => panic!("expected a spine tree, got {other:?}"),
        }
    }

    #[test]
    fn a_block_mapping_reads() {
        let tree = tree_of("name: build\non: push\n");
        tree.check().expect("well formed");
        assert_eq!(
            tree.source_language().expect("a language"),
            Some(SourceLanguage::YAML)
        );
    }

    #[test]
    fn a_github_workflow_reads() {
        // The case a flow-only reader could not read at all: block mappings,
        // block sequences, comments and multi-line scalars.
        let source = "# CI\nname: CI\n\non:\n  push:\n    branches: [main]\njobs:\n  test:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: actions/checkout@v4\n      - run: |\n          cargo fmt --all --check\n          cargo test\n";
        let tree = tree_of(source);
        tree.check().expect("well formed");
        assert_eq!(leaf_text(&tree, source), source, "lossless");
    }

    #[test]
    fn block_sequences_and_nesting_read() {
        let source = "items:\n  - one\n  - two:\n      deep: true\n";
        let tree = tree_of(source);
        tree.check().expect("well formed");
        assert_eq!(leaf_text(&tree, source), source);
        // The nesting is real: a key inside a sequence item.
        assert!(tree.pre_order_ids().into_iter().any(|id| {
            tree.node(id)
                .attribute("role")
                .and_then(|value| value.as_text())
                == Some("block_mapping_pair")
        }));
    }

    #[test]
    fn flow_style_still_reads() {
        let source = "{a: [1, two, true], b: null}\n";
        let tree = tree_of(source);
        tree.check().expect("well formed");
        assert_eq!(leaf_text(&tree, source), source);
    }

    #[test]
    fn documents_reconstruct_their_source() {
        for source in [
            "key: value\n",
            "# only a comment\n",
            "empty:\n",
            "multi: |\n  line one\n  line two\n",
            "folded: >\n  a\n  b\n",
            "anchored: &a\n  x: 1\ncopy: *a\n",
            "---\na: 1\n---\nb: 2\n",
            "",
        ] {
            let tree = tree_of(source);
            tree.check().unwrap_or_else(|e| panic!("{source:?}: {e}"));
            assert_eq!(leaf_text(&tree, source), source, "{source:?}");
        }
    }

    #[test]
    fn a_syntax_error_is_an_error_not_a_tree() {
        assert!(parse_yaml("a: [1, 2\n").is_err());
    }

    #[test]
    fn the_root_is_a_module() {
        let tree = tree_of("a: 1\n");
        let body = tree.body().expect("a body");
        assert_eq!(tree.node(body).node_type, NodeType::MODULE);
    }
}
