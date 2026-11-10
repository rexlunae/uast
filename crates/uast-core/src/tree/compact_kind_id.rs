use std::fmt;

use serde::{Deserialize, Serialize};

/// The position of a [`CompactKind`](super::CompactKind) in a
/// [`CompactTree`](super::CompactTree)'s kind table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct CompactKindId(pub(crate) u32);

impl CompactKindId {
    /// The table position.
    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

impl fmt::Display for CompactKindId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "kind {}", self.0)
    }
}
