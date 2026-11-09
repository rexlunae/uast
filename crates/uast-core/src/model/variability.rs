//! When a model variable may change.

use serde::{Deserialize, Serialize};

/// When a model variable may change: FMI's `variability`, from never to at
/// any time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Variability {
    /// Never.
    Constant,
    /// Only before the simulation starts.
    Fixed,
    /// Only at events the environment triggers.
    Tunable,
    /// Only at events.
    Discrete,
    /// At any time.
    Continuous,
}

impl Variability {
    /// Every variability, from least to most variable.
    pub const ALL: [Self; 5] = [
        Self::Constant,
        Self::Fixed,
        Self::Tunable,
        Self::Discrete,
        Self::Continuous,
    ];

    /// FMI's name for it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Constant => "constant",
            Self::Fixed => "fixed",
            Self::Tunable => "tunable",
            Self::Discrete => "discrete",
            Self::Continuous => "continuous",
        }
    }

    /// The variability FMI's name names.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }
}
