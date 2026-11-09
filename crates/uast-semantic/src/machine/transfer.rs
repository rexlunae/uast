use super::{Location, Value};
use serde::{Deserialize, Serialize};
use std::fmt;

/// One register transfer, `destination := value`.
///
/// An instruction's transfers happen together: every value is computed from the state
/// before the instruction, so `add rax, rbx` can set `rax` and the flags from the old
/// `rax` in either order.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Transfer {
    pub destination: Location,
    pub value: Value,
}

impl Transfer {
    /// `destination := value`.
    pub fn new(destination: Location, value: Value) -> Self {
        Self { destination, value }
    }
}

impl fmt::Display for Transfer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} := {}", self.destination, self.value)
    }
}
