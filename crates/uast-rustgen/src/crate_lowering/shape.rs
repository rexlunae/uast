#[allow(unused_imports)]
use super::*;

/// What the crate exposes.
pub struct Shape<'a> {
    /// Functions that are `pub` in a library crate.
    pub exported: &'a HashSet<String>,
    /// The function the binary's `main` runs and whose result is the exit status.
    pub entry: Option<&'a str>,
    /// The library vector operations go through.
    pub simd: crate::SimdBackend,
    /// Where the program's spans lie in its source files, when it has any.
    pub positions: Option<&'a super::Positions>,
    /// Items that belong to other crates of a workspace, when lowering one
    /// member crate.
    pub externals: Option<&'a super::ExternalCrates>,
}
