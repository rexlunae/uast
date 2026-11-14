use super::ReadFile;

/// A file of a crate offered to a merge, read and checked.
pub(super) enum FileContentRead {
    Rust(ReadFile),
    Text(String),
}
