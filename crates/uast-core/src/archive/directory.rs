use crate::archive::{ArchiveEntry, EntryMetadata};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Directory {
    pub name: String,
    pub metadata: EntryMetadata,
    pub children: Vec<ArchiveEntry>,
}

impl Directory {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            metadata: EntryMetadata::default(),
            children: Vec::new(),
        }
    }

    pub fn child(&self, name: &str) -> Option<&ArchiveEntry> {
        self.children.iter().find(|entry| entry.name() == name)
    }

    pub fn entry(&self, path: &str) -> Option<&ArchiveEntry> {
        let segments: Vec<&str> = path
            .split('/')
            .filter(|segment| !segment.is_empty() && *segment != ".")
            .collect();

        if segments.iter().any(|segment| *segment == "..") {
            return None;
        }

        let mut current = self;
        let mut matched: Option<&ArchiveEntry> = None;

        for (index, segment) in segments.iter().enumerate() {
            let entry = current.child(segment)?;
            matched = Some(entry);

            if index + 1 < segments.len() {
                let ArchiveEntry::Directory(directory) = entry else {
                    return None;
                };
                current = &**directory;
            }
        }

        matched
    }
}

#[cfg(test)]
mod tests {
    use super::Directory;
    use crate::archive::{ArchiveEntry, FileEntry};

    fn sample() -> Directory {
        let mut docs = Directory::new("docs");
        docs.children
            .push(FileEntry::text("readme.md", "hello").into());

        let mut root = Directory::new("");
        root.children.push(docs.into());
        root.children.push(FileEntry::text("top.txt", "top").into());

        root
    }

    #[test]
    fn child_finds_immediate_children_by_name() {
        let root = sample();

        assert!(matches!(
            root.child("docs"),
            Some(ArchiveEntry::Directory(_))
        ));
        assert_eq!(
            root.child("top.txt").map(ArchiveEntry::name),
            Some("top.txt")
        );
        assert!(root.child("missing").is_none());
    }

    #[test]
    fn entry_resolves_nested_paths() {
        let root = sample();

        assert_eq!(
            root.entry("docs/readme.md").map(ArchiveEntry::name),
            Some("readme.md")
        );
        assert_eq!(
            root.entry("/top.txt").map(ArchiveEntry::name),
            Some("top.txt")
        );
        assert_eq!(root.entry("docs").map(ArchiveEntry::name), Some("docs"));
        assert!(root.entry("docs/.").is_some());
    }

    #[test]
    fn entry_rejects_paths_that_leave_the_tree() {
        let root = sample();

        assert!(root.entry("top.txt/inner").is_none());
        assert!(root.entry("../escape").is_none());
        assert!(root.entry("missing/inner").is_none());
        assert!(root.entry("").is_none());
    }
}
