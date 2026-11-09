use std::fmt;

/// Invalid, unsupported, or over-budget DEPS input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DepsError {
    message: String,
}
impl DepsError {
    pub(crate) fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}
impl fmt::Display for DepsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for DepsError {}
impl From<anyhow::Error> for DepsError {
    fn from(value: anyhow::Error) -> Self {
        Self::new(format!("{value:#}"))
    }
}
