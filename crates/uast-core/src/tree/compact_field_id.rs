use std::fmt;

use serde::{Deserialize, Serialize};

/// The position of a field name in a [`CompactTree`](super::CompactTree)'s
/// field table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct CompactFieldId(pub(crate) u32);

impl CompactFieldId {
    /// The table position.
    pub const fn index(self) -> usize {
        self.0 as usize
    }
}

impl fmt::Display for CompactFieldId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "field {}", self.0)
    }
}
