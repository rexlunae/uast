//! What opening a file does first.

/// What `open`'s mode opens a file to do first: exactly one of `r`, `w`,
/// `a` and `x`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum FileOpening {
    /// `r`: read what is there.
    Read,
    /// `w`: empty it, then write.
    Write,
    /// `a`: write after what is there.
    Append,
    /// `x`: make it, refusing a file that is already there.
    Create,
}

impl FileOpening {
    /// The opening a mode letter names.
    pub(crate) fn from_letter(letter: char) -> Option<FileOpening> {
        match letter {
            'r' => Some(FileOpening::Read),
            'w' => Some(FileOpening::Write),
            'a' => Some(FileOpening::Append),
            'x' => Some(FileOpening::Create),
            _ => None,
        }
    }
}
