//! Why a regular expression does not compile.

/// What is wrong with a pattern, and the character of it where it is
/// wrong when that is known, as CPython's `re.error` has them (its `msg`
/// and `pos`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PatternFault {
    pub(crate) message: String,
    /// Counted in characters from the start of the pattern.
    pub(crate) position: Option<usize>,
}

impl PatternFault {
    /// What is wrong at the character `position`.
    pub(crate) fn at(message: String, position: usize) -> Self {
        Self {
            message,
            position: Some(position),
        }
    }

    /// The same fault in a pattern that has `before` more characters in
    /// front of the part it was found in.
    pub(crate) fn after(self, before: usize) -> Self {
        Self {
            position: self.position.map(|at| at + before),
            ..self
        }
    }
}

/// What is wrong, and nowhere in particular.
impl From<String> for PatternFault {
    fn from(message: String) -> Self {
        Self {
            message,
            position: None,
        }
    }
}
