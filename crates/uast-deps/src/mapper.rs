use uast_core::{Emitted, LiteralKind, MappingError, NodeType, structural};
use uast_treesitter::{KindMapper, comment, group, literal, name, token_attributes};

pub(crate) struct DepsKindMapper;
impl KindMapper for DepsKindMapper {
    fn map(&self, node: tree_sitter::Node<'_>, source: &str) -> Result<Emitted, MappingError> {
        match node.kind() {
            "module" => structural(NodeType::MODULE, Vec::new()),
            "identifier" => name(source[node.byte_range()].to_owned()),
            "integer" => literal(LiteralKind::Number),
            "string" => literal(LiteralKind::String),
            "true" | "false" => literal(LiteralKind::Boolean),
            "comment" => comment(),
            kind if !node.is_named() && node.child_count() == 0 => token_attributes(kind),
            kind => group(kind),
        }
    }
}
