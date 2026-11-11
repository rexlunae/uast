use std::cell::RefCell;

/// An open file. A file read whole when opened; one written is written to
/// the environment when closed.
pub(crate) struct PyFile {
    pub path: String,
    pub writing: bool,
    pub append: bool,
    /// What is left to read, or what has been written.
    pub buffer: RefCell<String>,
    pub closed: RefCell<bool>,
    /// Standard output (1) or error (2), which write straight through.
    pub stream: Option<u8>,
}
