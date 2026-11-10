use super::Destination;
use serde::{Deserialize, Serialize};

/// A call a function makes.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CallSite {
    /// The calling instruction, an index into
    /// [`LiftedProgram::instructions`](super::LiftedProgram::instructions).
    pub instruction: usize,
    /// The callee: another function's entry block, an external symbol, or a computed
    /// address.
    pub destination: Destination,
    /// Whether it is a tail call: a jump to another function's entry or to a symbol
    /// outside the program, which returns to this function's caller rather than here.
    pub tail: bool,
}
