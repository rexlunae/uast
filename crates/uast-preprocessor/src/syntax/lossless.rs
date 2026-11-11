use uast_core::{Emitted, MappingError, NodeType, structural};
use uast_treesitter::{KindMapper, group};

/// Keeps every grammar kind of the C and C++ text inside a preprocessor
/// tree, as the C frontend reads it: the translation unit is a module and
/// every other node a group named by its kind.
pub(super) struct Lossless;

impl KindMapper for Lossless {
    fn map(&self, node: tree_sitter::Node<'_>, _: &str) -> Result<Emitted, MappingError> {
        if node.parent().is_none() {
            structural(NodeType::MODULE, vec![])
        } else {
            group(node.kind())
        }
    }
}
