use super::{Effect, OpaqueEffect};
use serde::{Deserialize, Serialize};

/// What an instruction does, as far as the lifter knows.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Behaviour {
    /// The instruction is in the lifter's tables.
    Known(Effect),
    /// It is not, so only the registers it names are known.
    Opaque(OpaqueEffect),
}
