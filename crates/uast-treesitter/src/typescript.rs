//! TypeScript dialect over tree-sitter, exercised through the shared bridge.

use crate::KindMapper;
use crate::kind_mapper::{comment, group, literal, name, token_attributes};
use uast_core::SourceLanguage;
use uast_core::{Emitted, LiteralKind, MappingError, NodeType, structural};

/// Maps tree-sitter TypeScript node kinds onto spine node kinds.
#[derive(Debug, Default, Clone, Copy)]
pub struct TypeScriptKindMapper;

impl KindMapper for TypeScriptKindMapper {
    fn map(&self, node: tree_sitter::Node<'_>, source: &str) -> Result<Emitted, MappingError> {
        let kind = node.kind();
        match kind {
            "program" => structural(NodeType::MODULE, Vec::new()),
            "identifier"
            | "property_identifier"
            | "type_identifier"
            | "shorthand_property_identifier" => {
                name(node.utf8_text(source.as_bytes()).unwrap_or("").to_string())
            }
            "number" => literal(LiteralKind::Number),
            "string" | "template_string" => literal(LiteralKind::String),
            "true" | "false" => literal(LiteralKind::Boolean),
            // The spine's vocabulary is string|number|boolean|none; TypeScript's
            // `null` and `undefined` both map to `none`, and the lossless tree
            // keeps the original spelling.
            "null" | "undefined" => literal(LiteralKind::None),
            "comment" if node.child_count() == 0 => comment(),
            _ if !node.is_named() && node.child_count() == 0 => token_attributes(kind),
            _ => group(kind),
        }
    }
}

/// The tree-sitter TypeScript grammar.
pub fn language() -> tree_sitter::Language {
    tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into()
}

/// The tree-sitter TSX grammar, which additionally accepts JSX.
pub fn tsx_language() -> tree_sitter::Language {
    tree_sitter_typescript::LANGUAGE_TSX.into()
}

/// Parses `source` as TypeScript into a spine rooted at
/// `Root { language: "typescript" }`.
pub fn parse_typescript(source: &str) -> Result<uast_core::Uast, String> {
    crate::as_uast(
        language(),
        &SourceLanguage::TYPESCRIPT,
        &TypeScriptKindMapper,
        source,
    )
}

/// Parses `source` as TSX, rooted at `Root { language: "tsx" }`.
///
/// Separate from [`parse_typescript`] because `.tsx` allows JSX, which the
/// plain TypeScript grammar rejects: an extension has to pick the grammar.
pub fn parse_tsx(source: &str) -> Result<uast_core::Uast, String> {
    crate::as_uast(
        tsx_language(),
        &SourceLanguage::TSX,
        &TypeScriptKindMapper,
        source,
    )
}

#[cfg(test)]
mod tests {
    use super::{TypeScriptKindMapper, language, parse_tsx, parse_typescript, tsx_language};
    use crate::{leaf_text, parse_with};
    use uast_core::SourceLanguage;
    use uast_core::{NodeType, Uast};

    #[test]
    fn parses_a_program_into_a_module() {
        let tree = parse_with(
            language(),
            &SourceLanguage::TYPESCRIPT,
            &TypeScriptKindMapper,
            "const answer: number = 42;\n",
        )
        .expect("parses");
        tree.check().expect("well formed");
        let module = tree.node(tree.root()).children[0];
        assert_eq!(tree.node(module).node_type, NodeType::MODULE);
    }

    #[test]
    fn reconstructs_typescript_source_exactly() {
        let source = "interface P { x: number }\nfunction f(p: P): number {\n  return p.x;\n}\n";
        let tree = parse_with(
            language(),
            &SourceLanguage::TYPESCRIPT,
            &TypeScriptKindMapper,
            source,
        )
        .expect("parses");
        tree.check().expect("well formed");
        assert_eq!(leaf_text(&tree, source), source, "lossless");
    }

    #[test]
    fn rejects_typescript_that_does_not_parse() {
        assert!(parse_typescript("const = ;").is_err());
    }

    #[test]
    fn tsx_accepts_jsx_and_plain_typescript_does_not() {
        let source = "const view = <div>hi</div>;\n";
        assert!(parse_tsx(source).is_ok());
        assert!(parse_typescript(source).is_err());
    }

    #[test]
    fn the_envelope_root_records_the_dialect() {
        let uast = parse_tsx("const view = <p>x</p>;\n").expect("parses");
        let Uast::Tree(tree) = uast else {
            panic!("expected a tree");
        };
        let recorded = tree
            .node(tree.root())
            .attributes
            .iter()
            .find(|(k, _)| *k == uast_core::AttributeKey::Language)
            .and_then(|(_, v)| v.as_text());
        assert_eq!(recorded, Some("code:tsx"));
        // The TSX grammar is a distinct grammar from plain TypeScript.
        assert_ne!(format!("{:?}", language()), format!("{:?}", tsx_language()));
    }

    #[test]
    fn tsx_is_a_recognized_grammar() {
        // Devin review: `tsx` was recorded on the root but absent from the
        // dialect registry, so a TSX tree reported no grammar at all.
        use uast_core::LanguageBearing;
        let uast = parse_tsx("const view = <p>x</p>;\n").expect("parses");
        let Uast::Tree(tree) = uast else {
            panic!("expected a tree");
        };
        assert_eq!(tree.grammar().unwrap(), Some(uast_core::DialectId::TSX));
        assert_eq!(tree.dialect().unwrap(), Some(uast_core::DialectId::TSX));
        assert_eq!(
            tree.natural_language().unwrap(),
            None,
            "tsx is not a language"
        );
    }

    #[test]
    fn null_and_undefined_use_the_spine_literal_vocabulary() {
        for source in ["const x = null;\n", "const x = undefined;\n"] {
            let Uast::Tree(tree) = parse_typescript(source).expect("parses") else {
                panic!("expected a tree");
            };
            tree.check().expect("well formed");
            let kinds: Vec<String> = tree
                .pre_order_ids()
                .into_iter()
                .map(|id| tree.node(id))
                .filter(|n| n.node_type == NodeType::LITERAL)
                .flat_map(|n| {
                    n.attributes
                        .iter()
                        .filter(|(k, _)| k == "kind")
                        .filter_map(|(_, v)| v.as_text().map(str::to_owned))
                        .collect::<Vec<_>>()
                })
                .collect();
            assert_eq!(kinds, vec!["none".to_string()], "{source}");
        }
    }
}
