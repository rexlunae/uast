use crate::RecursionState;
use serde::{Deserialize, Serialize};

/// One `recursedeps` entry resolved against its document: which directory it
/// names, which file there holds its DEPS, and whether gclient reads it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RecursedDep {
    /// The dependency's checkout-relative directory, with the owner's
    /// directory prefixed when the document sets `use_relative_paths`.
    pub directory: String,
    /// The DEPS file name inside `directory`: the entry's own when it is a
    /// `(name, deps_file)` pair, else the owner's file name.
    pub deps_file: String,
    pub state: RecursionState,
}

impl RecursedDep {
    /// The checkout-relative path of the DEPS file to read next.
    pub fn deps_path(&self) -> String {
        join(&self.directory, &self.deps_file)
    }
}

/// Joins checkout-relative path segments with `/`, as DEPS names are written.
pub(crate) fn join(directory: &str, name: &str) -> String {
    match (directory.trim_end_matches('/'), name) {
        ("", name) => name.to_string(),
        (directory, "") => directory.to_string(),
        (directory, name) => format!("{directory}/{name}"),
    }
}
