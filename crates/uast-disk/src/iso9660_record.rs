//! One directory record of an ISO 9660 image.

use serde::{Deserialize, Serialize};

/// A file or directory as a directory record writes it.
///
/// The record gives a name, the sector its data begins at, how many bytes the data
/// is, and a flags byte whose bit 1 marks a directory. The name is not a path: a
/// record names one entry of one directory, and the path is the walk that found it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Iso9660Record {
    /// The name as the record writes it, without the `;1` version suffix.
    pub name: String,
    /// The sector the entry's data begins at.
    pub extent_lba: u32,
    /// How many bytes the entry's data occupies.
    pub data_bytes: u32,
    /// Whether the entry is a directory.
    pub is_directory: bool,
}

impl Iso9660Record {
    /// The name with the version suffix a file record carries.
    ///
    /// The format writes `README.TXT;1`, and the `;1` is a version rather than
    /// part of the name: every name a person reads omits it.
    pub fn name_of(raw: &str) -> String {
        match raw.split_once(';') {
            Some((name, _version)) => name.to_string(),
            None => raw.to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Iso9660Record;

    #[test]
    fn a_version_suffix_is_not_part_of_the_name() {
        assert_eq!(Iso9660Record::name_of("README.TXT;1"), "README.TXT");
        assert_eq!(Iso9660Record::name_of("BOOT"), "BOOT");
        assert_eq!(Iso9660Record::name_of(""), "");
    }
}
