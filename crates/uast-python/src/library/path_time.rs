//! Which of a file's times `os.path` is asked for.

use crate::library::FileStatus;

/// Which of a file's times: `getatime`, `getmtime` or `getctime`.
pub(crate) enum Time {
    Accessed,
    Modified,
    Changed,
}

impl Time {
    /// This time of the file `status` describes.
    pub(crate) fn of(&self, status: &FileStatus) -> f64 {
        match self {
            Time::Accessed => status.accessed,
            Time::Modified => status.modified,
            Time::Changed => status.changed,
        }
    }
}
