/// What a token of a preprocessed translation unit is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    Identifier,
    Number,
    Character,
    String,
    Punctuator,
    Other,
}
