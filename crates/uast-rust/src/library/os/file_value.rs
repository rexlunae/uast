use super::*;

/// A `File` open for writing (or reading): its path, and for reading
/// the bytes not yet read.
pub struct FileValue {
    pub path: PathBuf,
    pub unread: RefCell<Option<Vec<u8>>>,
}
