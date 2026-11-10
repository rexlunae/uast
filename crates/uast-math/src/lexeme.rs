//! One lexeme of a linear notation (UnicodeMath, AsciiMath).

use crate::LexemeKind;

/// One lexeme of a linear notation: what it is, and the bytes it was read from.
///
/// The linear notations differ in how they spell things and agree in what they
/// spell, so each has a lexer and they share one parser over these.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Lexeme {
    pub(crate) start: usize,
    pub(crate) end: usize,
    pub(crate) kind: LexemeKind,
}

impl Lexeme {
    pub(crate) fn new(start: usize, end: usize, kind: LexemeKind) -> Self {
        Self { start, end, kind }
    }
}
