//! What an entry of an FMI model structure declares.

use serde::{Deserialize, Serialize};

/// What an entry of an FMI model structure declares about the variable it
/// names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FmiDependencyKind {
    /// An output, and what it depends on.
    Output,
    /// The derivative of a continuous state.
    Derivative,
    /// A clocked state (FMI 3.0).
    ClockedState,
    /// A value computed during initialization.
    InitialUnknown,
    /// An event indicator (FMI 3.0).
    EventIndicator,
}

impl FmiDependencyKind {
    /// The name the tree gives it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Output => "output",
            Self::Derivative => "derivative",
            Self::ClockedState => "clockedState",
            Self::InitialUnknown => "initialUnknown",
            Self::EventIndicator => "eventIndicator",
        }
    }

    /// The kind an FMI 3.0 model-structure element names.
    pub fn from_v3_element(name: &str) -> Option<Self> {
        Some(match name {
            "Output" => Self::Output,
            "ContinuousStateDerivative" => Self::Derivative,
            "ClockedState" => Self::ClockedState,
            "InitialUnknown" => Self::InitialUnknown,
            "EventIndicator" => Self::EventIndicator,
            _ => return None,
        })
    }

    /// The kind an FMI 2.0 model-structure list (`Outputs`) holds.
    pub fn from_v2_list(name: &str) -> Option<Self> {
        Some(match name {
            "Outputs" => Self::Output,
            "Derivatives" => Self::Derivative,
            "InitialUnknowns" => Self::InitialUnknown,
            _ => return None,
        })
    }
}
