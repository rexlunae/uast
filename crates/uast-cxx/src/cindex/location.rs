use crate::FileId;

/// Where a cursor is: its file (none for the command line and built-in
/// macros), 1-based line and byte column, and byte offset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Location {
    pub file: Option<FileId>,
    pub line: u32,
    pub column: u32,
    pub offset: u32,
}
