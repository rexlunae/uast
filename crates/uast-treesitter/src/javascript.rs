//! JavaScript dialect over tree-sitter, exercised through the shared bridge.
//!
//! The crate's other JavaScript reader (`uast-javascript`) keeps SWC's module
//! AST, which is the language's own shape. This dialect is the spine one:
//! the same grammar `esprima` and `node` read, mapped onto the same
//! vocabulary TypeScript uses, so a script and its typed sibling map the
//! same construct the same way.

use crate::KindMapper;
use crate::kind_mapper::{comment, group, literal, name, token_attributes};
use uast_core::SourceLanguage;
use uast_core::{Emitted, LiteralKind, MappingError, NodeType, structural};

/// Maps tree-sitter JavaScript node kinds onto spine node kinds.
///
/// The mapping is TypeScript's, minus the type-only kinds: one vocabulary
/// serves both, so the same construct maps the same way in a `.js` and a
/// `.ts` file.
///
/// A function declaration is not mapped to `FUNCTION_DEF` — neither is
/// TypeScript's — so it stays a `Group` whose `role` is the grammar's
/// `function_declaration`. A consumer that wants to find functions reads the
/// role, not the node type; the two dialects agree on that.
#[derive(Debug, Default, Clone, Copy)]
pub struct JavaScriptKindMapper;

impl KindMapper for JavaScriptKindMapper {
    fn map(&self, node: tree_sitter::Node<'_>, source: &str) -> Result<Emitted, MappingError> {
        let kind = node.kind();
        match kind {
            "program" => structural(NodeType::MODULE, Vec::new()),
            "identifier"
            | "property_identifier"
            | "shorthand_property_identifier"
            | "shorthand_property_identifier_pattern"
            | "private_property_identifier"
            | "statement_identifier" => {
                name(node.utf8_text(source.as_bytes()).unwrap_or("").to_string())
            }
            "number" => literal(LiteralKind::Number),
            "string" | "template_string" => literal(LiteralKind::String),
            "true" | "false" => literal(LiteralKind::Boolean),
            // The spine's vocabulary is string|number|boolean|none; JavaScript's
            // `null` and `undefined` both map to `none`, and the lossless tree
            // keeps the original spelling.
            "null" | "undefined" => literal(LiteralKind::None),
            "comment" if node.child_count() == 0 => comment(),
            _ if !node.is_named() && node.child_count() == 0 => token_attributes(kind),
            _ => group(kind),
        }
    }
}

/// The tree-sitter JavaScript grammar.
pub fn language() -> tree_sitter::Language {
    tree_sitter_javascript::LANGUAGE.into()
}

/// Parses `source` as JavaScript into a spine rooted at
/// `Root { language: "code:javascript" }`.
pub fn parse_javascript(source: &str) -> Result<uast_core::Uast, String> {
    crate::as_uast(
        language(),
        &SourceLanguage::JAVASCRIPT,
        &JavaScriptKindMapper,
        source,
    )
}

#[cfg(test)]
mod tests {
    use super::{JavaScriptKindMapper, language, parse_javascript};
    use crate::{leaf_text, parse_with};
    use uast_core::SourceLanguage;
    use uast_core::{LanguageBearing, NodeType, Uast};

    fn tree_of(source: &str) -> uast_core::Tree {
        match parse_javascript(source).expect("the script parses") {
            Uast::Tree(tree) => tree,
            other => panic!("expected a spine tree, got {other:?}"),
        }
    }

    #[test]
    fn a_script_reads_into_a_module_rooted_at_its_language() {
        let tree = tree_of("const answer = 42;\n");
        tree.check().expect("well formed");
        assert_eq!(
            tree.source_language().expect("a language"),
            Some(SourceLanguage::JAVASCRIPT)
        );
        let body = tree.body().expect("a body");
        assert_eq!(tree.node(body).node_type, NodeType::MODULE);
    }

    #[test]
    fn the_tree_reconstructs_its_source() {
        let source = "// comment\nfunction f(a, b) {\n  return a + b; /* x */\n}\n";
        let tree = tree_of(source);
        assert_eq!(leaf_text(&tree, source), source);
    }

    #[test]
    fn jsx_and_modules_are_read() {
        let source = "import { x } from './m.js';\nexport const v = <p>{x}</p>;\n";
        let tree = tree_of(source);
        tree.check().expect("well formed");
        assert_eq!(leaf_text(&tree, source), source);
    }

    #[test]
    fn a_syntax_error_is_an_error_not_a_tree() {
        assert!(parse_javascript("const = ;").is_err());
    }

    #[test]
    fn a_function_is_a_group_whose_role_is_the_grammar_kind() {
        // The documented behaviour, pinned: the spine has a `FunctionDef`
        // node type, but neither this dialect nor TypeScript's emits it, so
        // a function is found by its role. Changing that is a vocabulary
        // decision for both dialects together, not a local one.
        let source = "function add(a, b) { return a + b; }\n";
        let tree = tree_of(source);
        let functions = tree
            .pre_order_ids()
            .into_iter()
            .map(|id| tree.node(id))
            .filter(|node| {
                node.node_type == NodeType::GROUP
                    && node.attribute("role").and_then(|value| value.as_text())
                        == Some("function_declaration")
            })
            .count();
        assert_eq!(functions, 1, "the declaration is a role-carrying group");
        assert!(
            tree.pre_order_ids()
                .into_iter()
                .all(|id| tree.node(id).node_type != NodeType::FUNCTION_DEF),
            "no node claims to be a FunctionDef"
        );
    }

    #[test]
    fn the_mapper_names_the_shared_vocabulary() {
        let source = "let n = 1;";
        let tree = parse_with(
            language(),
            &SourceLanguage::JAVASCRIPT,
            &JavaScriptKindMapper,
            source,
        )
        .expect("parses");
        assert_eq!(leaf_text(&tree, source), source);
        // The bound name is a `Name` leaf, as it is in TypeScript.
        let names = tree
            .pre_order_ids()
            .into_iter()
            .map(|id| tree.node(id))
            .filter(|node| node.is_leaf() && node.node_type == NodeType::NAME)
            .count();
        assert_eq!(names, 1, "`n` is the script's only name");
    }
}
