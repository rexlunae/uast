/// A piece of Word text and its location in the `WordDocument` stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WordPiece {
    /// Starting character position, measured in Word's UTF-16 code units.
    pub cp_start: u32,
    /// Exclusive ending character position.
    pub cp_end: u32,
    /// Byte offset in the `WordDocument` stream.
    pub offset: usize,
    /// Whether this piece uses the document's compressed encoding.
    pub compressed: bool,
    /// The piece descriptor's formatting modifier.
    pub modifier: u16,
}
