use crate::library::struct_code::StructCode;

/// One field of a `struct` format: its code, how many (or, for `s` and
/// `p`, the length in bytes), its size in bytes each, and where it starts.
pub(crate) struct StructField {
    pub code: StructCode,
    /// The format character as written, for messages (`'B' format
    /// requires ...`).
    pub written: char,
    pub count: usize,
    pub size: usize,
    pub offset: usize,
}
