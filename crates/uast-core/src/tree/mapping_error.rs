/// An error raised when a mapping would produce a tree the spine rejects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MappingError(String);

impl MappingError {
    /// A mapping error with `message` as its explanation.
    pub(crate) fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }

    /// A human-readable explanation.
    pub fn message(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for MappingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for MappingError {}
