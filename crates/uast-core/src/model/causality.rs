//! What a model variable is for.

use serde::{Deserialize, Serialize};

/// What a model variable is for: FMI's `causality`, the canonical vocabulary
/// the other equation-based formats map onto.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Causality {
    /// A value fixed for a simulation, set from outside.
    Parameter,
    /// A value computed from parameters.
    CalculatedParameter,
    /// A value the environment supplies.
    Input,
    /// A value the model supplies.
    Output,
    /// An internal value.
    Local,
    /// The variable the others are functions of, usually time.
    Independent,
    /// A parameter that changes the shape of other variables (FMI 3.0).
    StructuralParameter,
}

impl Causality {
    /// Every causality.
    pub const ALL: [Self; 7] = [
        Self::Parameter,
        Self::CalculatedParameter,
        Self::Input,
        Self::Output,
        Self::Local,
        Self::Independent,
        Self::StructuralParameter,
    ];

    /// FMI's name for it, `calculatedParameter`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Parameter => "parameter",
            Self::CalculatedParameter => "calculatedParameter",
            Self::Input => "input",
            Self::Output => "output",
            Self::Local => "local",
            Self::Independent => "independent",
            Self::StructuralParameter => "structuralParameter",
        }
    }

    /// The causality FMI's name names.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }
}
