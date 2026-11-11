use uast_core::{Emitted, MappingError, NodeType, structural};
use uast_treesitter::{KindMapper, comment, group};

/// Keeps every tree-sitter kind as the node's `syntax_kind`, which the
/// lowering reads.
pub(crate) struct PythonKindMapper;

impl KindMapper for PythonKindMapper {
    fn map(&self, node: tree_sitter::Node<'_>, _: &str) -> Result<Emitted, MappingError> {
        if node.parent().is_none() {
            structural(NodeType::MODULE, vec![])
        } else if node.kind() == "comment" {
            comment()
        } else {
            group(node.kind())
        }
    }
}
