//! Where an open file is.

use crate::library::path_module::{join, normpath};

/// Where an open file is: the path it is reached by, and what it is known
/// by among the files the program has written.
///
/// A program opens a file by a path that may be relative to the directory
/// it is in then, and the handle is of that file wherever the program goes
/// afterwards. So a handle keeps the absolute path it was opened by, and
/// reads and writes its file there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FilePlace {
    /// The path the file is reached by: the one it was opened by, from the
    /// directory the program was in then. It is as the program gave it, so
    /// that a link in it, and a `..` after one, lead where the system
    /// takes them.
    reach: String,
    /// What the file is known by
    /// ([`FileChanges`](crate::library::file_changes::FileChanges)):
    /// `reach` with `.` and `..` collapsed as text.
    known: String,
}

impl FilePlace {
    /// Of the file opened by `path` while the program is in `directory`.
    pub(crate) fn opened(directory: &str, path: &str) -> Self {
        // An absolute path is as the system has it, which on some systems
        // is not by a leading slash.
        let reach = if std::path::Path::new(path).is_absolute() {
            path.to_string()
        } else {
            join(&[directory.to_string(), path.to_string()])
        };
        let known = normpath(&reach);
        Self { reach, known }
    }

    /// The absolute path to read and write the file by.
    pub(crate) fn reach(&self) -> &str {
        &self.reach
    }

    /// What the file is known by, for telling when it is written.
    pub(crate) fn known(&self) -> &str {
        &self.known
    }
}

#[cfg(test)]
mod tests {
    use super::FilePlace;

    #[test]
    fn a_file_is_reached_as_it_was_opened_and_known_with_its_dots_collapsed() {
        let place = FilePlace::opened("/work/a", "link/../data.bin");
        assert_eq!(place.reach(), "/work/a/link/../data.bin");
        assert_eq!(place.known(), "/work/a/data.bin");
        let place = FilePlace::opened("/work/a", "/tmp/./x");
        assert_eq!((place.reach(), place.known()), ("/tmp/./x", "/tmp/x"));
    }
}
