//! How a model variable gets its initial value.

use serde::{Deserialize, Serialize};

/// How a model variable gets its initial value: FMI's `initial`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Initial {
    /// The start value is the initial value.
    Exact,
    /// The start value is a guess an iteration may change.
    Approx,
    /// The initial value is computed; a start value is not allowed.
    Calculated,
}

impl Initial {
    /// Every kind.
    pub const ALL: [Self; 3] = [Self::Exact, Self::Approx, Self::Calculated];

    /// FMI's name for it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Exact => "exact",
            Self::Approx => "approx",
            Self::Calculated => "calculated",
        }
    }

    /// The kind FMI's name names.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }
}
