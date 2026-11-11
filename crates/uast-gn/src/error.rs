use std::fmt;

/// A GN file that cannot be read or evaluated, and where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    /// The file, as GN names it (`//build/config/BUILDCONFIG.gn`).
    pub path: String,
    /// The line, from 1; 0 when the error is not at a place in a file.
    pub line: usize,
    /// The column, from 1.
    pub column: usize,
    pub message: String,
    /// The calls that led here, innermost first.
    pub trace: Vec<String>,
}

impl Error {
    /// An error at byte `offset` of `source`.
    pub(crate) fn at(path: &str, source: &str, offset: usize, message: impl Into<String>) -> Self {
        let before = &source.as_bytes()[..offset.min(source.len())];
        let line = before.iter().filter(|&&b| b == b'\n').count() + 1;
        let column = before
            .iter()
            .rposition(|&b| b == b'\n')
            .map_or(offset, |n| offset - n - 1)
            + 1;
        Self {
            path: path.to_string(),
            line,
            column,
            message: message.into(),
            trace: vec![],
        }
    }

    /// An error that is not at a place in a file.
    pub(crate) fn new(message: impl Into<String>) -> Self {
        Self {
            path: String::new(),
            line: 0,
            column: 0,
            message: message.into(),
            trace: vec![],
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.line > 0 {
            write!(f, "{}:{}:{}: ", self.path, self.line, self.column)?;
        } else if !self.path.is_empty() {
            write!(f, "{}: ", self.path)?;
        }
        f.write_str(&self.message)?;
        for call in &self.trace {
            write!(f, "\n  from {call}")?;
        }
        Ok(())
    }
}

impl std::error::Error for Error {}
