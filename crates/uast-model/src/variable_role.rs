//! What a model variable stands for in its format.

use serde::{Deserialize, Serialize};

/// What a variable is in the format that declares it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VariableRole {
    /// An SBML compartment, whose value is its size.
    Compartment,
    /// An SBML species, whose value is its amount or concentration.
    Species,
    /// An SBML parameter of the whole model.
    Parameter,
    /// An SBML parameter of one kinetic law.
    LocalParameter,
    /// A CellML variable of a component.
    Variable,
}

impl VariableRole {
    /// The role as a tree attribute names it, `local_parameter`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Compartment => "compartment",
            Self::Species => "species",
            Self::Parameter => "parameter",
            Self::LocalParameter => "local_parameter",
            Self::Variable => "variable",
        }
    }
}
