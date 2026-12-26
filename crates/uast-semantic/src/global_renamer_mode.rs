/// What a global renamer pass does with the names it reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GlobalRenamerMode {
    /// Record closure targets whose capture binds the renamed name as a
    /// local that shadows the global.
    Collect,
    /// Find lexical closure targets that need their captures normalized into
    /// explicit leading parameters.
    Probe,
    /// Rewrite free references to the global.
    Rename,
}
