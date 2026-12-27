use uast_core::{Emitted, MappingError, NodeType, SourceLanguage, Tree, structural};
use uast_treesitter::{KindMapper, group, parse_with};

/// Keeps every grammar kind, as the C frontend expects.
struct Lossless;

impl KindMapper for Lossless {
    fn map(&self, node: tree_sitter::Node<'_>, _: &str) -> Result<Emitted, MappingError> {
        if node.parent().is_none() {
            structural(NodeType::MODULE, vec![])
        } else {
            group(node.kind())
        }
    }
}

/// Parses preprocessed C source into the lossless tree the C lowering reads.
pub(crate) fn parse_c(source: &str) -> Result<Tree, String> {
    let dialect: SourceLanguage = "code:c".parse().map_err(|e| format!("{e}"))?;
    parse_with(tree_sitter_c::LANGUAGE.into(), &dialect, &Lossless, source)
}
