use std::fmt;
use std::path::{Path, PathBuf};

/// Why a frontend could not lower one source file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrontendError {
    message: String,
    path: Option<PathBuf>,
    line: Option<usize>,
    column: Option<usize>,
    construct: Option<String>,
}

impl FrontendError {
    /// An error saying `message` without a source location.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            path: None,
            line: None,
            column: None,
            construct: None,
        }
    }

    /// An error in `construct` at the 1-based `line` and `column` of `path`.
    pub fn located(
        path: impl AsRef<Path>,
        line: usize,
        column: usize,
        construct: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            message: message.into(),
            path: Some(path.as_ref().to_path_buf()),
            line: Some(line),
            column: Some(column),
            construct: Some(construct.into()),
        }
    }

    /// This error with `path` attached when it has none.
    pub fn with_path(mut self, path: impl AsRef<Path>) -> Self {
        if self.path.is_none() {
            self.path = Some(path.as_ref().to_path_buf());
        }
        self
    }

    /// The error's message.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// The file the error is in, when one is named.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// The 1-based line, when one is named.
    pub fn line(&self) -> Option<usize> {
        self.line
    }

    /// The 1-based column, when one is named.
    pub fn column(&self) -> Option<usize> {
        self.column
    }

    /// The construct the error is about, when one is named.
    pub fn construct(&self) -> Option<&str> {
        self.construct.as_deref()
    }
}

impl fmt::Display for FrontendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(path) = &self.path {
            write!(f, "{}", path.display())?;
            if let (Some(line), Some(column)) = (self.line, self.column) {
                write!(f, ":{line}:{column}")?;
            }
            write!(f, ": ")?;
        }
        if let Some(construct) = &self.construct {
            write!(f, "{construct}: ")?;
        }
        f.write_str(&self.message)
    }
}

impl std::error::Error for FrontendError {}

#[cfg(test)]
mod tests {
    use super::FrontendError;
    use std::path::Path;

    #[test]
    fn display_names_location_and_construct() {
        let bare = FrontendError::new("unsupported construct");
        assert_eq!(bare.to_string(), "unsupported construct");
        assert_eq!(bare.path(), None);
        let located = FrontendError::located("main.syn", 3, 7, "macro", "cannot lower");
        assert_eq!(located.to_string(), "main.syn:3:7: macro: cannot lower");
        assert_eq!(located.path(), Some(Path::new("main.syn")));
        assert_eq!(located.line(), Some(3));
        assert_eq!(located.column(), Some(7));
        assert_eq!(located.construct(), Some("macro"));
        assert_eq!(located.message(), "cannot lower");
        let attached = bare.clone().with_path("src/a.syn");
        assert_eq!(attached.path(), Some(Path::new("src/a.syn")));
        assert_eq!(attached.to_string(), "src/a.syn: unsupported construct");
        assert_eq!(attached.clone().with_path("other.syn"), attached);
    }
}
