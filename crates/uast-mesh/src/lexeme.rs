//! One run of bytes of a text mesh.

use crate::lexeme_kind::LexemeKind;

/// One lexeme: its kind and the bytes it covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Lexeme {
    pub(crate) kind: LexemeKind,
    pub(crate) start: usize,
    pub(crate) end: usize,
}

impl Lexeme {
    /// The bytes this lexeme covers.
    pub(crate) fn bytes(self, source: &[u8]) -> &[u8] {
        &source[self.start..self.end]
    }

    /// Whether this lexeme is the word `text`.
    pub(crate) fn is(self, source: &[u8], text: &str) -> bool {
        self.kind == crate::lexeme_kind::LexemeKind::Word && self.bytes(source) == text.as_bytes()
    }
}
