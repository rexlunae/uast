use std::fmt;

/// Why a build could not be read or evaluated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildError {
    message: String,
}

impl BuildError {
    /// An error saying `message`.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }

    /// The message.
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for BuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for BuildError {}

impl From<String> for BuildError {
    fn from(message: String) -> Self {
        Self::new(message)
    }
}

impl From<&str> for BuildError {
    fn from(message: &str) -> Self {
        Self::new(message)
    }
}

impl From<std::io::Error> for BuildError {
    fn from(error: std::io::Error) -> Self {
        Self::new(error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::BuildError;

    #[test]
    fn display_and_error_preserve_the_message() {
        let error = BuildError::new("no synthetic build file");
        assert_eq!(error.message(), "no synthetic build file");
        assert_eq!(error.to_string(), "no synthetic build file");
        let as_error: &dyn std::error::Error = &error;
        assert_eq!(as_error.to_string(), "no synthetic build file");
        assert_eq!(BuildError::from("from str"), BuildError::new("from str"));
        assert_eq!(
            BuildError::from(String::from("from string")),
            BuildError::new("from string")
        );
        let io = std::io::Error::other("io failed");
        assert_eq!(BuildError::from(io).message(), "io failed");
    }
}
