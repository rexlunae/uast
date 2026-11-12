use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// An open file. A file read whole when opened; what is written to one goes
/// to the environment as it is written, so nothing is lost if the program
/// never closes it.
pub(crate) struct PyFile {
    pub path: String,
    pub writing: bool,
    /// The mode it was opened in, as `mode` gives it.
    pub mode: Rc<str>,
    /// Opened with `b`: read as bytes, and written from bytes. What is left
    /// to read then holds one character per byte.
    pub binary: bool,
    /// What is left to read.
    pub buffer: RefCell<String>,
    pub closed: RefCell<bool>,
    /// Standard output (1) or error (2), which write straight through.
    pub stream: Option<u8>,
    /// Made by this open (mode `x`): written only while it is still the
    /// file at its path, never through a link or another file put there
    /// since.
    pub own: bool,
    /// Which file this open made (device and inode), where that is known.
    pub made: Option<(u64, u64)>,
    /// The error handling a text stream was given (`reconfigure(errors=)`),
    /// over the one it starts with.
    pub errors: RefCell<Option<Rc<str>>>,
    /// The binary stream under a standard text stream (`buffer`), made
    /// once so every access, and `detach`, gives the same one.
    pub under: RefCell<Option<uast_eval::Value>>,
    /// What a text file's text is read and written in, and its name as
    /// the program gave it (`encoding`); `reconfigure` changes both.
    pub encoding: Cell<crate::library::encoding::Encoding>,
    pub encoding_name: RefCell<Rc<str>>,
    /// The error decoding a text file's contents raised, raised again by
    /// each read rather than by `open`, as CPython raises it.
    pub undecodable: RefCell<Option<uast_eval::Exception>>,
    /// A text file's contents as read, kept until a read takes from them,
    /// so that `reconfigure` before then decodes them again its way.
    pub contents: RefCell<Option<Rc<[u8]>>>,
}
