/// One file of the emitted crate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmittedFile {
    /// The file's path, relative to the crate root.
    pub path: String,
    /// The file's complete contents.
    pub contents: String,
}

impl EmittedFile {
    /// An emitted file at `path` holding `contents`.
    pub fn new(path: impl Into<String>, contents: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            contents: contents.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::EmittedFile;

    #[test]
    fn emitted_file_keeps_path_and_contents() {
        let file = EmittedFile::new("Cargo.toml", "[package]\nname = \"demo\"\n");
        assert_eq!(file.path, "Cargo.toml");
        assert!(file.contents.contains("demo"));
    }
}
