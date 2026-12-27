use std::path::PathBuf;

/// The checkout path recorded by a `backend.mk` fragment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreeOrigin {
    /// The checkout root itself (from `topsrcdir`, a top-level `backend.mk`,
    /// or `srcdir` with the fragment's relative object directory stripped).
    Root(PathBuf),
    /// A `srcdir` whose suffix did not match the fragment's relative object
    /// directory, kept as a path inside the checkout.
    Subdir(PathBuf),
}

impl TreeOrigin {
    /// The checkout path, as written by the fragment.
    pub fn display_path(&self) -> String {
        match self {
            TreeOrigin::Root(p) | TreeOrigin::Subdir(p) => p.to_string_lossy().into_owned(),
        }
    }
}
