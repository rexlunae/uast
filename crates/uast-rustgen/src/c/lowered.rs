#[allow(unused_imports)]
use super::*;

/// The semantic program for a set of C files, with what the Rust side needs.
pub struct Lowered {
    pub program: Program,
    /// Functions with external linkage (not `static`).
    pub exported: HashSet<String>,
    /// The name `main` was lowered to, when the input defines it.
    pub entry: Option<String>,
    /// Where the program's spans lie in the files.
    pub positions: crate::crate_lowering::Positions,
}
