use std::fmt;

/// Why a program could not be lowered: the token where the construct
/// starts, when there is one, and what it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LowerError {
    /// The index of the unit's token the construct starts at.
    pub at: Option<usize>,
    /// Which of the translation units lowered together `at` is in.
    pub unit: usize,
    pub message: String,
    /// The function a call names that no unit lowered defines, by its
    /// qualified name: a unit that defines it, linked in, may get past
    /// the error.
    pub undefined: Option<String>,
    /// Whether `unit` is set: by the innermost unit the error left.
    pub(crate) placed: bool,
}

impl LowerError {
    pub(crate) fn at(at: usize, message: impl Into<String>) -> Self {
        Self {
            at: Some(at),
            unit: 0,
            message: message.into(),
            undefined: None,
            placed: false,
        }
    }

    pub(crate) fn new(message: impl Into<String>) -> Self {
        Self {
            at: None,
            unit: 0,
            message: message.into(),
            undefined: None,
            placed: false,
        }
    }
}

impl LowerError {
    /// The error, its token in translation unit `unit` unless an inner
    /// unit's already.
    pub(crate) fn in_unit(mut self, unit: usize) -> Self {
        if !self.placed {
            self.unit = unit;
            self.placed = true;
        }
        self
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
