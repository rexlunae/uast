use std::fmt;

/// Something the parser could not read: where, and what it expected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    /// The token it stopped at.
    pub at: usize,
    pub message: String,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}
