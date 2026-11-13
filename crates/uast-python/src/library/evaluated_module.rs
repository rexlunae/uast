/// A file that was read and evaluated as a module, nothing having been
/// compiled for it or the file having changed since.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EvaluatedModule {
    /// The file as it was loaded, which is relative when what led to it
    /// is (a relative `sys.path` entry): what the module sees as
    /// `__file__`, and what a compiled module is registered under, with
    /// `name`.
    pub path: String,
    /// The module it was loaded as (`"__main__"` for a script).
    pub name: String,
    /// Whether it was loaded as a package: an `__init__.py` found by
    /// importing the package it is of.
    pub package: bool,
    /// The file's absolute path in the tree the program sees, taken from
    /// the directory the program was in when it loaded it.
    pub file: String,
}
