//! Which files the program has written, so that a handle holding a file's
//! contents can tell when they are no longer the file's.

use std::collections::HashMap;

/// How often each file has been written since the program began.
///
/// An open file holds what it read when it was opened. Another handle on
/// the same file, a call that writes it whole, or a program run meanwhile
/// may change the file under it; a handle compares the count it last saw
/// with the count now, and reads the file again when they differ.
///
/// A file is known by its absolute path, `..` collapsed as text: a file
/// written under another name (through a link) is not seen to change.
#[derive(Debug, Default)]
pub(crate) struct FileChanges {
    /// Writes of each file, by its place.
    written: HashMap<String, u64>,
    /// How many programs have been run, any of which may have written any
    /// file.
    ran: u64,
}

impl FileChanges {
    /// How often the file at `place` may have changed so far. It only
    /// grows.
    pub(crate) fn of(&self, place: &str) -> u64 {
        self.ran + self.written.get(place).copied().unwrap_or(0)
    }

    /// Counts a write of the file at `place`.
    pub(crate) fn wrote(&mut self, place: &str) {
        match self.written.get_mut(place) {
            Some(count) => *count += 1,
            None => {
                self.written.insert(place.to_string(), 1);
            }
        }
    }

    /// Counts a program run, which may have written any file.
    pub(crate) fn ran(&mut self) {
        self.ran += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::FileChanges;

    #[test]
    fn a_write_changes_its_file_and_a_run_changes_every_file() {
        let mut changes = FileChanges::default();
        assert_eq!(changes.of("/a"), 0);
        changes.wrote("/a");
        changes.wrote("/a");
        assert_eq!((changes.of("/a"), changes.of("/b")), (2, 0));
        changes.ran();
        assert_eq!((changes.of("/a"), changes.of("/b")), (3, 1));
    }
}
