/// Something the translation recorded for a reader of the emitted crate: a
/// declined rewrite, a dynamic module, or a boundary left as stated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrationNote {
    /// The source file or module the note applies to, when one is named.
    pub path: Option<String>,
    /// What was decided and why.
    pub message: String,
}

impl MigrationNote {
    /// A note about the translation as a whole.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            path: None,
            message: message.into(),
        }
    }

    /// A note about `path`.
    pub fn at(path: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            path: Some(path.into()),
            message: message.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::MigrationNote;

    #[test]
    fn notes_keep_their_optional_path() {
        let whole = MigrationNote::new("dynamic runtime used");
        assert!(whole.path.is_none());
        assert_eq!(whole.message, "dynamic runtime used");
        let located = MigrationNote::at("pkg/mod.py", "dynamic module");
        assert_eq!(located.path.as_deref(), Some("pkg/mod.py"));
        assert_eq!(located.message, "dynamic module");
    }
}
