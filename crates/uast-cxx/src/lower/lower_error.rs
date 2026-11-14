use std::fmt;

/// Why a program could not be lowered: the token where the construct
/// starts, when there is one, and what it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LowerError {
    /// The index of the unit's token the construct starts at.
    pub at: Option<usize>,
    pub message: String,
}

impl LowerError {
    pub(crate) fn at(at: usize, message: impl Into<String>) -> Self {
        Self {
            at: Some(at),
            message: message.into(),
        }
    }

    pub(crate) fn new(message: impl Into<String>) -> Self {
        Self {
            at: None,
            message: message.into(),
        }
    }
}

impl fmt::Display for LowerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.at {
            Some(at) => write!(f, "token {at}: {}", self.message),
            None => f.write_str(&self.message),
        }
    }
}

impl std::error::Error for LowerError {}
