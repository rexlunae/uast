//! The per-dialect half of the tree-sitter bridge.

use uast_core::{
    Emitted, LiteralKind, MappingError, TokenKind, group as g, literal as lit, name as nm, token,
};

/// Maps one tree-sitter node onto a spine node type and its attributes.
///
/// A dialect implements only this. Everything else — walking the CST,
/// converting the gaps tree-sitter omits into trivia, keeping spans byte-exact
/// — is done by the shared walker, so implementations cannot disagree about
/// structure or break the lossless invariant.
pub trait KindMapper {
    /// The spine node for a tree-sitter node whose source text is `source`.
    ///
    /// Returning [`Emitted`] rather than a bare `NodeType` means the
    /// vocabulary constraints are checked where the mapping is written, not
    /// later in `Tree::check` on corpus input.
    fn map(&self, node: tree_sitter::Node<'_>, source: &str) -> Result<Emitted, MappingError>;
}
/// The attributes for a keyword or punctuation leaf.
///
/// A keyword is a `word` [`TokenKind`]; the spelling goes in `role`, so a
/// structure-only consumer can still tell `def` from `return`.
pub fn token_attributes(kind: &str) -> Result<Emitted, MappingError> {
    let class = if kind.chars().any(char::is_alphabetic) {
        TokenKind::Word
    } else {
        TokenKind::Symbol
    };
    token(class, Some(kind))
}

/// A `Group` carrying the source node kind as its role.
pub fn group(kind: &str) -> Result<Emitted, MappingError> {
    g(kind)
}

/// A `Name` leaf holding an identifier's text.
pub fn name(text: String) -> Result<Emitted, MappingError> {
    nm(text)
}

/// A `Literal` leaf.
pub fn literal(kind: LiteralKind) -> Result<Emitted, MappingError> {
    lit(kind)
}

/// A comment `Token` leaf.
pub fn comment() -> Result<Emitted, MappingError> {
    token(TokenKind::Comment, None)
}
