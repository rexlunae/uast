use serde::{Deserialize, Serialize};
use std::fmt;

/// A definition in a [`DataFlow`](super::DataFlow): its index in
/// [`definitions`](super::DataFlow::definitions).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct DefinitionId(pub usize);

impl fmt::Display for DefinitionId {
    /// `d3`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "d{}", self.0)
    }
}
