use std::ops::Range;

/// One lexical piece of an assembly source: a comment, or one statement's text.
///
/// The scanner cuts a source into pieces before any statement is parsed, because what
/// starts a comment depends on where it falls (inside a string it is text) and what
/// separates statements depends on the syntax; a statement never contains a comment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Piece {
    /// A line or block comment, marker included.
    Comment(Range<usize>),
    /// One statement, trimmed of surrounding whitespace.
    Statement(Range<usize>),
}
