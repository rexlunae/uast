use crate::parsed_file::ParsedFile;
use std::rc::Rc;

/// Where code is running: the file whose tree it is, the directory relative
/// paths and labels are read against, and the toolchain.
#[derive(Clone)]
pub(crate) struct Frame {
    pub file: Rc<ParsedFile>,
    /// Source-absolute, ending with `/`. In a template's body it is the
    /// directory of the file that invoked the template.
    pub dir: Rc<str>,
    /// Index of the toolchain in the loader's toolchains.
    pub toolchain: usize,
}
