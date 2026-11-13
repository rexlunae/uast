use crate::{Code, Value};
use uast_semantic::Program;

/// What the host gives for an imported module.
pub enum ModuleSource {
    /// A module the host made itself (a library it supplies natively).
    Value(Value),
    /// A program to run; the module is what its top level binds.
    Program(Program),
    /// A compiled program to run ([`Code::compiled`]); the module is what
    /// its top level binds.
    Compiled(Code),
}
