#[allow(unused_imports)]
use super::*;
use uast_core::{Emitted, MappingError, NodeType, structural};
use uast_treesitter::{KindMapper, group};

/// Keeps every grammar kind, as the lowering reads it: for the C a kept
/// constant's value is parsed from.
pub(crate) struct Lossless;

impl KindMapper for Lossless {
    fn map(
        &self,
        node: tree_sitter::Node<'_>,
        _: &str,
    ) -> std::result::Result<Emitted, MappingError> {
        if node.parent().is_none() {
            structural(NodeType::MODULE, vec![])
        } else {
            group(node.kind())
        }
    }
}
