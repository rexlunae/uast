//! Rust dialect over tree-sitter, exercised through the shared bridge.

use crate::KindMapper;
use crate::kind_mapper::{comment, group, literal, name, token_attributes};
use uast_core::{AttributeValue, NodeType};

/// Maps tree-sitter Rust node kinds onto spine node types.
#[derive(Debug, Default, Clone, Copy)]
pub struct RustKindMapper;

impl KindMapper for RustKindMapper {
    fn map(
        &self,
        node: tree_sitter::Node<'_>,
        source: &str,
    ) -> (NodeType, Vec<(String, AttributeValue)>) {
        let kind = node.kind();
        match kind {
            "source_file" => (NodeType::MODULE, Vec::new()),
            "identifier" | "field_identifier" | "type_identifier" | "primitive_type" => {
                name(node.utf8_text(source.as_bytes()).unwrap_or("").to_string())
            }
            "integer_literal" | "float_literal" => literal("number"),
            "string_literal" | "raw_string_literal" | "char_literal" => literal("string"),
            "boolean_literal" => literal("boolean"),
            "line_comment" | "block_comment" if node.child_count() == 0 => comment(),
            _ if !node.is_named() && node.child_count() == 0 => {
                (NodeType::TOKEN, token_attributes(kind))
            }
            _ => group(kind),
        }
    }
}

/// The tree-sitter grammar this dialect parses with.
pub fn language() -> tree_sitter::Language {
    tree_sitter_rust::LANGUAGE.into()
}

/// Parses `source` as Rust into a spine rooted at `Root { language: "rust" }`.
pub fn parse_rust(source: &str) -> Result<uast_core::Uast, String> {
    crate::as_uast(language(), "rust", &RustKindMapper, source)
}

#[cfg(test)]
mod tests {
    use super::{RustKindMapper, language};
    use crate::{KindMapper, leaf_text, parse_with};
    use uast_core::{NodeType, Uast};

    #[test]
    fn parses_a_source_file_into_a_module() {
        let tree =
            parse_with(language(), "rust", &RustKindMapper, "fn demo() {}\n").expect("parses");
        tree.check().expect("well formed");
        let module = tree.node(tree.root()).children[0];
        assert_eq!(tree.node(module).node_type, NodeType::MODULE);
    }

    #[test]
    fn reconstructs_rust_source_exactly() {
        let source = "pub struct P {\n    x: u32,\n}\n\nfn f(p: &P) -> u32 {\n    p.x\n}\n";
        let tree = parse_with(language(), "rust", &RustKindMapper, source).expect("parses");
        tree.check().expect("well formed");
        assert_eq!(leaf_text(&tree, source), source, "lossless");
    }

    #[test]
    fn rejects_rust_that_does_not_parse() {
        assert!(parse_with(language(), "rust", &RustKindMapper, "fn {").is_err());
    }

    #[test]
    fn the_envelope_root_records_the_dialect() {
        let uast = super::parse_rust("let x = 1;\n").expect("parses");
        let Uast::Tree(tree) = uast else {
            panic!("expected a tree");
        };
        let root = tree.node(tree.root());
        let language = root
            .attributes
            .iter()
            .find(|(k, _)| k == "language")
            .and_then(|(_, v)| v.as_text());
        assert_eq!(language, Some("rust"));
    }

    #[test]
    fn rust_keywords_become_token_leaves() {
        let mapper = RustKindMapper;
        let mut parser = tree_sitter::Parser::new();
        parser.set_language(&language()).unwrap();
        let cst = parser.parse("fn demo() {}", None).unwrap();
        let node = cst
            .root_node()
            .child(0)
            .and_then(|n| n.child(0))
            .expect("the fn keyword");
        let (node_type, attrs) = mapper.map(node, "fn demo() {}");
        assert_eq!(node_type, NodeType::TOKEN);
        assert!(
            attrs
                .iter()
                .any(|(k, v)| k == "role" && v.as_text() == Some("fn")),
            "{attrs:?}"
        );
    }
}
