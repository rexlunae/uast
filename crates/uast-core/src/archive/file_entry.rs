use crate::archive::{EntryMetadata, FileContent, FileFormat};
use crate::{DecodeError, Encoded, Uast};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileEntry {
    pub name: String,
    pub metadata: EntryMetadata,
    pub content: FileContent,
}

impl FileEntry {
    /// The format this entry is written in, read from its name.
    pub fn format(&self) -> Option<FileFormat> {
        FileFormat::of_path(&self.name)
    }

    pub fn text(name: impl Into<String>, source: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            metadata: EntryMetadata::default(),
            content: FileContent::Text(Uast::from_text(source.into())),
        }
    }

    pub fn binary(name: impl Into<String>, bytes: impl Into<Vec<u8>>) -> Self {
        Self {
            name: name.into(),
            metadata: EntryMetadata::default(),
            content: FileContent::Binary(bytes.into()),
        }
    }

    /// Decodes raw bytes under the encoding declared on `data` and stores
    /// the decoded text as file content.
    pub fn encoded(name: impl Into<String>, data: Encoded) -> Result<Self, DecodeError> {
        Ok(Self {
            name: name.into(),
            metadata: EntryMetadata::default(),
            content: FileContent::Text(data.parse()?),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::FileEntry;
    use crate::Uast;
    use crate::archive::FileContent;
    use crate::{Encoded, Encoding};

    #[test]
    fn text_entries_tokenize_their_source_into_a_uast() {
        let entry = FileEntry::text("hello.txt", "hi 42");

        assert_eq!(entry.name, "hello.txt");
        assert!(entry.metadata.size.is_none());

        let FileContent::Text(Uast::Document(document)) = entry.content else {
            panic!("expected a text document");
        };
        assert_eq!(document.source, "hi 42");
    }

    #[test]
    fn binary_entries_keep_raw_bytes() {
        let entry = FileEntry::binary("blob.bin", vec![0u8, 1, 2]);

        assert_eq!(entry.content, FileContent::Binary(vec![0, 1, 2]));
    }

    #[test]
    fn empty_text_entries_are_empty_uasts() {
        let entry = FileEntry::text("empty.txt", "");

        assert_eq!(entry.content, FileContent::Text(Uast::Empty));
    }

    #[test]
    fn encoded_entries_decode_their_bytes_into_text() {
        let entry = FileEntry::encoded(
            "utf16.txt",
            Encoded::new([0x68u8, 0x00, 0x69, 0x00], Encoding::Utf16LittleEndian),
        )
        .expect("expected valid UTF-16");

        assert_eq!(entry.name, "utf16.txt");

        let FileContent::Text(Uast::Document(document)) = entry.content else {
            panic!("expected a text document");
        };
        assert_eq!(document.source, "hi");
    }

    #[test]
    fn encoded_entries_report_decoding_failures() {
        let result = FileEntry::encoded("bad.txt", Encoded::new([0xFFu8], Encoding::Ascii));

        assert!(result.is_err());
    }
}
