use crate::BuildSystem;
use std::path::PathBuf;

/// A file that belongs to a build system, found in a source tree.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BuildFile {
    /// The file, relative to the root of the tree it was found in.
    pub path: PathBuf,
    /// The build system the file belongs to.
    pub system: BuildSystem,
}
