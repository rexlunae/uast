use std::fmt;

/// Invalid language identity at a text or attribute boundary.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct LanguageError(pub(crate) String);

impl LanguageError {
    /// A failure reported by another crate, such as a realizer that cannot
    /// write a word for the features it was given.
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for LanguageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for LanguageError {}
