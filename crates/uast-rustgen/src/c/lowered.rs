#[allow(unused_imports)]
use super::*;

/// The semantic program for a set of C files, with what the Rust side needs.
pub struct Lowered {
    pub program: Program,
    /// Functions with external linkage (not `static`).
    pub exported: HashSet<String>,
    /// The name `main` was lowered to, when the input defines it.
    pub entry: Option<String>,
    /// What the C declarations say of the program's pointers, for
    /// [`Program::infer_references`] to check: what each pointer parameter
    /// is declared to point at, and the functions other code may call (the
    /// exported ones, when the program is a library).
    pub claims: uast_semantic::Claims,
    /// Where the program's spans lie in the files.
    pub positions: crate::crate_lowering::Positions,
}
