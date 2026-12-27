use std::fmt;

/// Why a TypeScript module cannot be lowered to the static layer, with the
/// source location of the construct that stopped it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeScriptLowerError {
    construct: String,
    message: String,
    line: usize,
    column: usize,
}

impl TypeScriptLowerError {
    /// An error about `construct` at the 1-based `line` and `column`.
    pub fn located(
        construct: impl Into<String>,
        message: impl Into<String>,
        line: usize,
        column: usize,
    ) -> Self {
        Self {
            construct: construct.into(),
            message: message.into(),
            line,
            column,
        }
    }

    /// The construct the error is about.
    pub fn construct(&self) -> &str {
        &self.construct
    }

    /// The error's message.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// The 1-based line.
    pub fn line(&self) -> usize {
        self.line
    }

    /// The 1-based column.
    pub fn column(&self) -> usize {
        self.column
    }
}

impl fmt::Display for TypeScriptLowerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}:{}: {}: {}",
            self.line, self.column, self.construct, self.message
        )
    }
}

impl std::error::Error for TypeScriptLowerError {}
