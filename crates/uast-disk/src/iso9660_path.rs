//! One entry an ISO 9660 walk reached, and the directories it passed through.

use serde::{Deserialize, Serialize};

use crate::Iso9660Record;

/// A record a walk reached, with the names of the directories above it.
///
/// The record's own name is not repeated in `directory`: the path is the directories the walk
/// passed through, then the record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Iso9660Path {
    /// The directories from the root down to the one holding the record; empty for the root.
    pub directory: Vec<String>,
    pub record: Iso9660Record,
}

impl Iso9660Path {
    /// The path as text, with `/` between the names.
    pub fn path(&self) -> String {
        let mut names = self.directory.clone();
        names.push(self.record.name.clone());
        names.join("/")
    }
}

#[cfg(test)]
mod tests {
    use super::Iso9660Path;
    use crate::Iso9660Record;

    #[test]
    fn the_path_is_the_directories_then_the_name() {
        let path = Iso9660Path {
            directory: vec!["DOCS".to_string(), "DEEP".to_string()],
            record: Iso9660Record {
                name: "LEAF.TXT".to_string(),
                extent_lba: 30,
                data_bytes: 4,
                is_directory: false,
            },
        };
        assert_eq!(path.path(), "DOCS/DEEP/LEAF.TXT");
    }
}
