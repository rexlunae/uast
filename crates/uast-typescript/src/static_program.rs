use std::collections::HashSet;
use uast_semantic::Program;

/// A statically lowered TypeScript module: its program, the entry function
/// when it is an executable module, and the functions outside code may call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaticProgram {
    /// The lowered program.
    pub program: Program,
    /// The entry function, when the module is executable.
    pub entry: Option<String>,
    /// The names of the functions the module exports.
    pub exported: HashSet<String>,
}
