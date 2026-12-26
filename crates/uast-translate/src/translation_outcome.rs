use crate::{CopyEntry, EmittedFile, FileCoverage, MigrationNote};

/// What a translation produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TranslationOutcome {
    /// The emitted Cargo package's name.
    pub package: String,
    /// The generated crate files.
    pub emitted: Vec<EmittedFile>,
    /// Files kept verbatim from the source tree.
    pub copies: Vec<CopyEntry>,
    /// What happened to every source file.
    pub coverage: FileCoverage,
    /// What the translation recorded for its readers.
    pub notes: Vec<MigrationNote>,
}

impl TranslationOutcome {
    /// An empty outcome for `package`.
    pub fn new(package: impl Into<String>) -> Self {
        Self {
            package: package.into(),
            emitted: Vec::new(),
            copies: Vec::new(),
            coverage: FileCoverage::new(),
            notes: Vec::new(),
        }
    }

    /// The emitted file at `path`.
    pub fn file(&self, path: &str) -> Option<&EmittedFile> {
        self.emitted.iter().find(|file| file.path == path)
    }

    /// The contents of the emitted file at `path`.
    pub fn contents(&self, path: &str) -> Option<&str> {
        self.file(path).map(|file| file.contents.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::TranslationOutcome;
    use crate::EmittedFile;

    #[test]
    fn outcome_finds_emitted_files_by_path() {
        let mut outcome = TranslationOutcome::new("demo");
        assert!(outcome.file("src/main.rs").is_none());
        outcome
            .emitted
            .push(EmittedFile::new("src/main.rs", "fn main() {}\n"));
        assert_eq!(
            outcome.file("src/main.rs").map(|file| file.path.as_str()),
            Some("src/main.rs")
        );
        assert_eq!(outcome.contents("src/main.rs"), Some("fn main() {}\n"));
    }
}
