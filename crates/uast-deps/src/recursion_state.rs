use serde::{Deserialize, Serialize};

/// Whether gclient would recurse into a `recursedeps` entry, and if not, why.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RecursionState {
    /// The directory is an active Git dependency: its DEPS file is read.
    Active,
    /// No `deps` entry names the directory.
    NotADependency,
    /// The `deps` entry, or its Git `url`, is missing or `None`, so nothing is
    /// checked out there.
    Removed,
    /// The `deps` entry's `condition` is false for this environment.
    ConditionFalse,
    /// The dependency is CIPD or GCS content, which has no DEPS file.
    NotGit,
}

impl RecursionState {
    /// Whether the directory's DEPS file is read.
    pub const fn is_active(self) -> bool {
        matches!(self, Self::Active)
    }
}
