use crate::token_kind::TokenKind;

/// One token of a GN file: its kind and the bytes it spans.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Token {
    pub kind: TokenKind,
    pub start: usize,
    pub end: usize,
}

impl Token {
    /// The token's text in `source`.
    pub fn text(self, source: &str) -> &str {
        &source[self.start..self.end]
    }
}
