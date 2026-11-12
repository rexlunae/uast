//! Whether a file is read and written as bytes or as text.

use std::rc::Rc;

/// Whether a file is read and written as bytes (`b`) or as text.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum FileForm {
    /// Read as bytes, and written from bytes.
    Binary,
    /// Read and written as text. It carries the mode as the program wrote
    /// it, which is what a text file reports as its `mode` (`'+w'` stays
    /// `'+w'`), as CPython's does.
    Text(Rc<str>),
}
