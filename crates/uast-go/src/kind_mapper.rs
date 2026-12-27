use uast_core::{Emitted, LiteralKind, MappingError, NodeType, structural};
use uast_treesitter::{comment, group, literal, name, token_attributes};

/// Maps tree-sitter Go node kinds onto spine node kinds, keeping every
/// grammar kind as the node's role so the lossless tree stays faithful.
#[derive(Debug, Default, Clone, Copy)]
pub struct GoKindMapper;

impl uast_treesitter::KindMapper for GoKindMapper {
    fn map(&self, node: tree_sitter::Node<'_>, source: &str) -> Result<Emitted, MappingError> {
        let kind = node.kind();
        match kind {
            "source_file" => structural(NodeType::MODULE, Vec::new()),
            "identifier" | "package_identifier" | "type_identifier" | "field_identifier"
            | "label_name" => name(node.utf8_text(source.as_bytes()).unwrap_or("").to_string()),
            "int_literal" | "float_literal" | "imaginary_literal" => literal(LiteralKind::Number),
            "interpreted_string_literal"
            | "raw_string_literal"
            | "interpreted_string_literal_content"
            | "raw_string_literal_content"
            | "rune_literal"
            | "escape_sequence" => literal(LiteralKind::String),
            "true" | "false" => literal(LiteralKind::Boolean),
            "nil" => literal(LiteralKind::None),
            "comment" if node.child_count() == 0 => comment(),
            _ if !node.is_named() && node.child_count() == 0 => token_attributes(kind),
            _ => group(kind),
        }
    }
}

/// The tree-sitter Go grammar.
pub fn language() -> tree_sitter::Language {
    tree_sitter_go::LANGUAGE.into()
}
