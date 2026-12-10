use super::lossless::Lossless;
use uast_core::{AttributeKey, AttributeValue, NodeId, TreeBuilder};
use uast_treesitter::{CFamilyLanguage, spine_from_cst};

/// The parser for the C or C++ between directives.
pub(super) struct Embedded {
    language: CFamilyLanguage,
    parser: Option<tree_sitter::Parser>,
}

impl Embedded {
    pub(super) fn new(language: CFamilyLanguage) -> Self {
        let mut parser = tree_sitter::Parser::new();
        let parser = parser
            .set_language(&language.grammar())
            .is_ok()
            .then_some(parser);
        Embedded { language, parser }
    }

    /// `source[start..end]` read as C or C++ and grafted over those bytes,
    /// or `None` when it is not that on its own.
    pub(super) fn read(
        &mut self,
        b: &mut TreeBuilder,
        source: &[u8],
        start: usize,
        end: usize,
    ) -> Option<NodeId> {
        let code = std::str::from_utf8(&source[start..end]).ok()?;
        let cst = self.parser.as_mut()?.parse(code, None)?;
        let root = cst.root_node();
        if root.has_error() {
            return None;
        }
        let dialect = self.language.source_language();
        let tree = spine_from_cst(root, &dialect, &Lossless, code).ok()?;
        let body = tree.body()?;
        b.graft(
            &tree,
            body,
            start as u64,
            vec![(
                AttributeKey::Language.into(),
                AttributeValue::Text(dialect.to_string()),
            )],
        )
        .ok()
    }
}
