use uast_core::Span;

/// A piece of a sentence before it is a word: what the segmenter gave, and
/// where it stood in the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    pub text: String,
    pub span: Span,
}
