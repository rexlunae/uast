//! What a Modelica token is.

/// The lexical class of a Modelica token (Modelica 3.6 §2.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ModelicaTokenKind {
    /// Spaces, tabs and line ends.
    Space,
    /// A `//` or `/* */` comment.
    Comment,
    /// An identifier, quoted (`'x y'`) or not, or a keyword.
    Ident,
    /// An unsigned number.
    Number,
    /// A `"…"` string.
    String,
    /// An operator or punctuation.
    Symbol,
}

impl ModelicaTokenKind {
    /// Whether the parser passes over it.
    pub(crate) fn is_trivia(self) -> bool {
        matches!(self, Self::Space | Self::Comment)
    }
}
