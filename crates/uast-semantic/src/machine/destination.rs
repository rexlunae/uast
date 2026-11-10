use super::{BlockId, Target, Value};
use serde::{Deserialize, Serialize};

/// Where an edge or a call leads.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Destination {
    /// A block of the same program.
    Block(BlockId),
    /// Back to the function's caller.
    Return,
    /// Somewhere the program does not hold: a symbol it does not define (an external
    /// function, a PLT stub) or an address none of its instructions has.
    External(Target),
    /// An address computed when the instruction runs: an indirect branch or call, or a
    /// jump through a table. It is recorded as the lifted value, not guessed.
    Unresolved(Value),
}
