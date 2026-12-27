use std::path::PathBuf;

/// One Cargo crate a [`WorkspacePlan`](crate::WorkspacePlan) emits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceCrate {
    /// The Cargo package name, also the crate identifier its dependents use.
    pub name: String,
    /// The build targets whose sources compile into this crate.
    pub targets: Vec<String>,
    /// The source files compiled into this crate, relative to the source root.
    pub sources: Vec<PathBuf>,
    /// The other planned crates this crate depends on, by name.
    pub dependencies: Vec<String>,
    /// Whether any target in the crate is an executable.
    pub binary: bool,
}
