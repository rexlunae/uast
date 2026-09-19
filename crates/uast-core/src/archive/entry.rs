use crate::archive::{Directory, EntryMetadata, FileEntry, Link, Special};
use serde::{Deserialize, Serialize};

/// Entries are boxed so a directory of children pays pointer-sized cost per
/// entry instead of the full payload size of the largest variant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArchiveEntry {
    Directory(Box<Directory>),
    File(Box<FileEntry>),
    Link(Box<Link>),
    Special(Box<Special>),
}

impl ArchiveEntry {
    pub fn name(&self) -> &str {
        match self {
            Self::Directory(entry) => &entry.name,
            Self::File(entry) => &entry.name,
            Self::Link(entry) => &entry.name,
            Self::Special(entry) => &entry.name,
        }
    }

    pub fn metadata(&self) -> &EntryMetadata {
        match self {
            Self::Directory(entry) => &entry.metadata,
            Self::File(entry) => &entry.metadata,
            Self::Link(entry) => &entry.metadata,
            Self::Special(entry) => &entry.metadata,
        }
    }

    pub fn is_directory(&self) -> bool {
        matches!(self, Self::Directory(_))
    }
}

impl From<Directory> for ArchiveEntry {
    fn from(value: Directory) -> Self {
        Self::Directory(value.into())
    }
}

impl From<FileEntry> for ArchiveEntry {
    fn from(value: FileEntry) -> Self {
        Self::File(value.into())
    }
}

impl From<Link> for ArchiveEntry {
    fn from(value: Link) -> Self {
        Self::Link(value.into())
    }
}

impl From<Special> for ArchiveEntry {
    fn from(value: Special) -> Self {
        Self::Special(value.into())
    }
}

#[cfg(test)]
mod tests {
    use super::ArchiveEntry;
    use crate::archive::{Directory, FileEntry, Link, LinkKind, Special, SpecialKind};

    #[test]
    fn entries_expose_name_metadata_and_kind() {
        let file = FileEntry::text("readme.md", "hello");
        let entry = ArchiveEntry::File(file.into());

        assert_eq!(entry.name(), "readme.md");
        assert!(!entry.is_directory());
        assert_eq!(entry.metadata().size, None);

        let directory = ArchiveEntry::Directory(Directory::new("docs").into());
        assert_eq!(directory.name(), "docs");
        assert!(directory.is_directory());
    }

    #[test]
    fn entries_convert_from_their_variants() {
        let mut directory = Directory::new("docs");
        directory
            .children
            .push(FileEntry::text("readme.md", "hello").into());
        directory.children.push(
            Link {
                name: "latest".to_string(),
                metadata: Default::default(),
                kind: LinkKind::Symbolic,
                target: "readme.md".to_string(),
            }
            .into(),
        );
        directory.children.push(
            Special {
                name: "pipe".to_string(),
                metadata: Default::default(),
                kind: SpecialKind::Fifo,
            }
            .into(),
        );

        let ArchiveEntry::Directory(directory) = ArchiveEntry::from(directory) else {
            panic!("expected a directory entry");
        };
        assert_eq!(directory.children.len(), 3);
        assert_eq!(
            directory.child("latest").map(ArchiveEntry::name),
            Some("latest")
        );
    }
}
