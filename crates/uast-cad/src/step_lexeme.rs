//! One run of bytes in a STEP file.

use crate::step_lexeme_kind::StepLexemeKind;

/// A lexeme: its kind and where it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct StepLexeme {
    pub(crate) kind: StepLexemeKind,
    pub(crate) start: usize,
    pub(crate) end: usize,
}

impl StepLexeme {
    /// The bytes it covers.
    pub(crate) fn bytes(self, source: &[u8]) -> &[u8] {
        &source[self.start..self.end]
    }
}
