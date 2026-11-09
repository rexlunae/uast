use std::fmt;

/// A unit or quantity that cannot be read, or a conversion that has no answer.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct UnitError(String);

impl UnitError {
    pub(crate) fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for UnitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for UnitError {}
