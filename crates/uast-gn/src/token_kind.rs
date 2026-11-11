/// The kind of a GN token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum TokenKind {
    Identifier,
    Integer,
    String,
    /// `true` or `false`.
    Boolean,
    /// `if` or `else`.
    Keyword,
    /// `=`, `+=`, `-=`, `==`, `!=`, `<`, `<=`, `>`, `>=`, `&&`, `||`, `!`,
    /// `+` or `-`.
    Operator,
    /// `(`, `)`, `[`, `]`, `{`, `}`, `,` or `.`.
    Punctuation,
    /// `#` to the end of the line.
    Comment,
}
