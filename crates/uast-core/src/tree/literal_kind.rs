/// The literal vocabulary of spec 0001 §5.2.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiteralKind {
    String,
    Number,
    Boolean,
    None,
}

impl LiteralKind {
    /// The canonical attribute string.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::String => "string",
            Self::Number => "number",
            Self::Boolean => "boolean",
            Self::None => "none",
        }
    }
}
