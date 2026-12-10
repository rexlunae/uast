use crate::{Error, NodeKind, lexer, parser::Parser};
use uast_core::{AttributeKey, AttributeValue, NodeType, Span, Tree};

/// The language of a GN syntax tree.
pub const LANGUAGE: &str = "code:gn";

/// Reads a GN file (`BUILD.gn`, a `.gni` import, `.gn`, `args.gn`) into its
/// syntax tree. `path` names the file in errors.
///
/// The tree is lossless: every token, comments included, is a leaf whose
/// span is where it was written, under the node of the construct it belongs
/// to. Nodes carry their [`NodeKind`] in `syntax_kind` and the nearest core
/// node type (an assignment is `Assignment`, a call `Call`, a condition
/// `If`, a list `Array`, ...).
pub fn parse(source: &str, path: &str) -> Result<Tree, Error> {
    let tokens = lexer::lex(source, path)?;
    let mut p = Parser::new(source, path, tokens);
    let file = p.file()?;
    let span = p.b.span_of(file).unwrap_or(Span::EMPTY);
    let root =
        p.b.push(
            NodeType::ROOT,
            span,
            vec![(
                AttributeKey::Language.into(),
                AttributeValue::Text(LANGUAGE.into()),
            )],
            &[file],
        )
        .map_err(|e| Error::new(format!("{path}: the syntax tree is not well formed: {e}")))?;
    p.b.finish(root)
        .map_err(|e| Error::new(format!("{path}: the syntax tree is not well formed: {e}")))
}

/// The kind of a node of a GN syntax tree.
pub fn kind_of(tree: &Tree, id: uast_core::NodeId) -> Option<NodeKind> {
    tree.node(id)
        .attribute(AttributeKey::SyntaxKind)
        .and_then(AttributeValue::as_text)
        .and_then(NodeKind::from_name)
}
