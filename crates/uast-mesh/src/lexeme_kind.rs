//! What a run of bytes in a text mesh is.

use uast_core::TokenKind;

/// The kind of one lexeme of a text mesh format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LexemeKind {
    /// Spaces and tabs, and a line continuation (`\` before a line end).
    Space,
    /// One line end, `\n` or `\r\n` (or a lone `\r`).
    Newline,
    /// A comment, from its marker to the end of the line.
    Comment,
    /// Anything else up to the next space: a keyword, a number, a name.
    Word,
}

impl LexemeKind {
    /// The token kind a lexeme of this kind is written as, for a word that is
    /// not a number.
    pub(crate) fn token_kind(self) -> TokenKind {
        match self {
            Self::Space | Self::Newline => TokenKind::Whitespace,
            Self::Comment => TokenKind::Comment,
            Self::Word => TokenKind::Word,
        }
    }
}
