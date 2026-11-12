use uast_core::{Emitted, MappingError, NodeType, structural};
use uast_treesitter::{KindMapper, comment, group};

/// Keeps every tree-sitter kind as the node's `syntax_kind`, which the
/// lowering reads.
pub(crate) struct RustSyntaxMapper;

impl KindMapper for RustSyntaxMapper {
    fn map(&self, node: tree_sitter::Node<'_>, _: &str) -> Result<Emitted, MappingError> {
        if node.parent().is_none() {
            structural(NodeType::MODULE, vec![])
        } else if matches!(node.kind(), "line_comment" | "block_comment") {
            comment()
        } else {
            group(node.kind())
        }
    }
}
