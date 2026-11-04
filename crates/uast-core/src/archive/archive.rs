use crate::archive::{ArchiveEntry, Directory, FileFormat};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Archive {
    pub name: String,
    pub root: Directory,
}

impl Archive {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            root: Directory::new(String::new()),
        }
    }

    /// The container format the archive was read from, taken from its name.
    pub fn format(&self) -> Option<FileFormat> {
        FileFormat::of_path(&self.name)
    }

    pub fn entry(&self, path: &str) -> Option<&ArchiveEntry> {
        self.root.entry(path)
    }
}

#[cfg(test)]
mod tests {
    use super::Archive;
    use crate::archive::{ArchiveEntry, Directory, FileEntry};

    #[test]
    fn new_builds_an_archive_with_an_unnamed_root() {
        let archive = Archive::new("bundle.tar");

        assert_eq!(archive.name, "bundle.tar");
        assert_eq!(archive.root.name, "");
        assert!(archive.root.children.is_empty());
    }

    #[test]
    fn entry_resolves_paths_from_the_root() {
        let mut docs = Directory::new("docs");
        docs.children
            .push(FileEntry::text("readme.md", "hello").into());

        let mut archive = Archive::new("bundle.tar");
        archive.root.children.push(docs.into());
        archive
            .root
            .children
            .push(FileEntry::text("top.txt", "top").into());

        assert_eq!(
            archive.entry("docs/readme.md").map(ArchiveEntry::name),
            Some("readme.md")
        );
        assert!(archive.entry("missing.txt").is_none());
    }
}
