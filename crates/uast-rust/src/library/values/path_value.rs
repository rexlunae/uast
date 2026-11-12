use super::*;

/// A `PathBuf` (and `Path`): a path that can change in place.
pub struct PathValue(pub RefCell<std::path::PathBuf>);
