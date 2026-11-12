use crate::library::file_mode::FileMode;
use std::cell::RefCell;
use std::rc::Rc;

/// An open file. A file read whole when opened; what is written to one goes
/// to the environment as it is written, so nothing is lost if the program
/// never closes it.
pub(crate) struct PyFile {
    pub path: String,
    /// The mode it was opened in. A binary file's text left to read holds
    /// one character per byte.
    pub mode: FileMode,
    /// What is left to read.
    pub buffer: RefCell<String>,
    pub closed: RefCell<bool>,
    /// Standard output (1) or error (2), which write straight through.
    pub stream: Option<u8>,
    /// Which file this open made (mode `x`), as device and inode, where
    /// that is known. A file made by this open is written only while it is
    /// still the file at its path, never through a link or another file
    /// put there since.
    pub made: Option<(u64, u64)>,
    /// The error handling a text stream was given (`reconfigure(errors=)`),
    /// over the one it starts with.
    pub errors: RefCell<Option<Rc<str>>>,
    /// The binary stream under a standard text stream (`buffer`), made
    /// once so every access, and `detach`, gives the same one.
    pub under: RefCell<Option<uast_eval::Value>>,
}
