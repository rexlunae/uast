use std::fmt;

/// Why a Go file could not be parsed or lowered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    /// The 1-based line of the error, or zero when no location is known.
    pub line: usize,
    /// The 1-based column of the error, or zero when no location is known.
    pub column: usize,
    /// What went wrong.
    pub message: String,
}

impl Error {
    /// An error at `line` and `column` saying `message`.
    pub fn located(line: usize, column: usize, message: impl Into<String>) -> Self {
        Self {
            line,
            column,
            message: message.into(),
        }
    }

    /// An error without a source location.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            line: 0,
            column: 0,
            message: message.into(),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.line > 0 {
            write!(f, "{}:{}: ", self.line, self.column)?;
        }
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}
