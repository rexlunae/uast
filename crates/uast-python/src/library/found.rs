/// Where a module was found on the search path.
pub(crate) enum Found {
    /// Its file, and whether it is a package's `__init__.py`.
    File(String, bool),
    /// Folders of its name with no `__init__.py`: a namespace package.
    Namespace(Vec<String>),
}
