use std::cell::RefCell;
use std::fs::File;
use std::rc::Rc;

/// What one of a program's open file descriptors reaches.
#[derive(Debug)]
pub enum Descriptor {
    /// A file the program opened.
    File(File),
    /// The process's own standard input.
    Stdin,
    /// The process's own standard output.
    Stdout,
    /// The process's own standard error.
    Stderr,
    /// Bytes written are kept here (a test's view of standard output).
    Captured(Rc<RefCell<Vec<u8>>>),
    /// Reads give nothing; writes are dropped.
    Empty,
}
