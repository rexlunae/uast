use serde::{Deserialize, Serialize};

/// Identifies a lifetime parameter on a function or type definition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct LifetimeId(pub u16);

impl std::fmt::Display for LifetimeId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "'a{}", self.0)
    }
}
