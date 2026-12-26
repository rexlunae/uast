use std::path::PathBuf;

/// One file kept verbatim in the emitted crate, copied from the source tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyEntry {
    /// The file in the source tree.
    pub source: PathBuf,
    /// Where the copy goes, relative to the emitted crate root.
    pub destination: String,
}

impl CopyEntry {
    /// A copy of `source` to `destination`.
    pub fn new(source: impl Into<PathBuf>, destination: impl Into<String>) -> Self {
        Self {
            source: source.into(),
            destination: destination.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::CopyEntry;
    use std::path::PathBuf;

    #[test]
    fn copy_entry_keeps_source_and_destination() {
        let entry = CopyEntry::new("vendor/crate/src/lib.rs", "vendor/src/lib.rs");
        assert_eq!(entry.source, PathBuf::from("vendor/crate/src/lib.rs"));
        assert_eq!(entry.destination, "vendor/src/lib.rs");
    }
}
