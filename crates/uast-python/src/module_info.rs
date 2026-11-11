/// Which module a file is, for `__name__`, `__file__` and relative imports.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModuleInfo {
    /// The module's dotted name (`"__main__"` for a script).
    pub name: String,
    /// The path it was read from.
    pub file: String,
    /// The package relative imports resolve against (`""` for none).
    pub package: String,
    /// Run where names are already bound (by `exec` and `eval`): the
    /// module's own names (`__name__` and the rest) are not set, and the
    /// names it assigns are made only where they are missing.
    pub in_place: bool,
}
