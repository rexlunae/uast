//! The file format an archive-shaped value was read from.

use crate::archive::{Archive, FileEntry, FileFormat};

/// The format a file or an archive is written in.
///
/// An [`Archive`] and a [`FileEntry`] answer the same question from the same
/// place — the name they were read under — so the trait is what lets a caller
/// ask it without knowing which of the two it holds, the way
/// [`LanguageBearing`](crate::LanguageBearing) lets a tree, a fragment and a
/// stream segment each answer what language they are.
pub trait FormatBearing {
    /// The name the format is read from.
    fn name(&self) -> &str;

    /// The format that name is written in.
    fn format(&self) -> Option<FileFormat> {
        FileFormat::of_path(self.name())
    }
}

impl FormatBearing for Archive {
    fn name(&self) -> &str {
        &self.name
    }
}

impl FormatBearing for FileEntry {
    fn name(&self) -> &str {
        &self.name
    }
}

#[cfg(test)]
mod tests {
    use super::FormatBearing;
    use crate::archive::{Archive, FileEntry, FileFormat};

    #[test]
    fn archives_and_entries_answer_the_same_question() {
        let archive = Archive::new("bundle.tar.gz");
        let entry = FileEntry::binary("shard.safetensors", vec![0u8]);

        assert_eq!(FormatBearing::format(&archive), Some(FileFormat::Gzip));
        assert_eq!(FormatBearing::format(&entry), Some(FileFormat::Safetensors));
    }

    #[test]
    fn a_name_without_an_extension_has_no_format() {
        let entry = FileEntry::text("README", "hello");

        assert_eq!(FormatBearing::format(&entry), None);
    }
}
