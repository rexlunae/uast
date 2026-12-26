use std::fmt;
use std::path::PathBuf;

/// Why a translation was refused.
///
/// A refusal names every reason found in the tree, not only the first: an
/// unsupported language file beside a lowering error reports both, and no
/// crate is emitted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TranslateError {
    messages: Vec<String>,
    unsupported_files: Vec<PathBuf>,
}

impl TranslateError {
    /// A refusal with one `message`.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            messages: vec![message.into()],
            unsupported_files: Vec::new(),
        }
    }

    /// A refusal from lowering or generation messages and the files no
    /// frontend handled.
    pub fn from_parts(messages: Vec<String>, unsupported_files: Vec<PathBuf>) -> Self {
        Self {
            messages,
            unsupported_files,
        }
    }

    /// Both refusals' messages and unsupported files.
    pub fn combine(mut self, other: Self) -> Self {
        self.messages.extend(other.messages);
        self.unsupported_files.extend(other.unsupported_files);
        self
    }

    /// The lowering and generation messages, in report order.
    pub fn messages(&self) -> &[String] {
        &self.messages
    }

    /// The files no registered frontend handled.
    pub fn unsupported_files(&self) -> &[PathBuf] {
        &self.unsupported_files
    }

    /// How many files no registered frontend handled.
    pub fn unsupported_count(&self) -> usize {
        self.unsupported_files.len()
    }

    /// Whether this refusal has anything to report.
    pub fn is_empty(&self) -> bool {
        self.messages.is_empty() && self.unsupported_files.is_empty()
    }
}

impl fmt::Display for TranslateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut wrote = false;
        if !self.unsupported_files.is_empty() {
            let count = self.unsupported_files.len();
            let plural = if count == 1 { "" } else { "s" };
            let example = &self.unsupported_files[0];
            write!(
                f,
                "{count} unsupported language file{plural} (example: {})",
                example.display()
            )?;
            wrote = true;
        }
        for message in &self.messages {
            if wrote {
                f.write_str("\n")?;
            }
            f.write_str(message)?;
            wrote = true;
        }
        if !wrote {
            f.write_str("translation refused")?;
        }
        Ok(())
    }
}

impl std::error::Error for TranslateError {}

#[cfg(test)]
mod tests {
    use super::TranslateError;
    use std::path::PathBuf;

    #[test]
    fn display_reports_unsupported_count_example_and_every_message() {
        let error = TranslateError::from_parts(
            vec!["main.syn: broken source".into()],
            vec![PathBuf::from("main.rb")],
        );
        let text = error.to_string();
        assert!(text.contains("1 unsupported language file"));
        assert!(text.contains("main.rb"));
        assert!(text.contains("main.syn: broken source"));
        assert_eq!(error.unsupported_count(), 1);
        assert_eq!(error.unsupported_files(), [PathBuf::from("main.rb")]);
        assert_eq!(error.messages(), ["main.syn: broken source".to_string()]);
        assert!(!error.is_empty());

        let plain = TranslateError::new("no build system");
        assert_eq!(plain.to_string(), "no build system");

        let combined = plain.clone().combine(error);
        assert_eq!(combined.messages().len(), 2);
        assert_eq!(combined.unsupported_count(), 1);
        assert_eq!(
            TranslateError::from_parts(vec![], vec![]).to_string(),
            "translation refused"
        );
    }
}
