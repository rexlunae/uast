use std::fmt;

/// Why a JavaScript module could not be lowered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JavaScriptLowerError {
    message: String,
    construct: Option<String>,
}

impl JavaScriptLowerError {
    /// An error saying `message`.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            construct: None,
        }
    }

    /// An error about `construct` saying `message`.
    pub fn unsupported(construct: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            construct: Some(construct.into()),
        }
    }

    /// The error's message.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// The construct the error is about, when one is named.
    pub fn construct(&self) -> Option<&str> {
        self.construct.as_deref()
    }
}

impl fmt::Display for JavaScriptLowerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(construct) = &self.construct {
            write!(f, "{construct}: ")?;
        }
        f.write_str(&self.message)
    }
}

impl std::error::Error for JavaScriptLowerError {}
