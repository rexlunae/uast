//! A variable an SBML or CellML model declares.

use serde::{Deserialize, Serialize};
use uast_core::{Causality, Variability};

use crate::VariableRole;

/// A variable an SBML or CellML model declares.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelVariable {
    /// Byte offset of the declaring element.
    pub offset: u64,
    /// The SBML `id` or the CellML `name`.
    pub name: String,
    /// The CellML component or the SBML reaction the variable belongs to,
    /// `None` for one of the whole model.
    pub scope: Option<String>,
    pub role: VariableRole,
    pub unit: Option<String>,
    /// Stated by a CellML 1.x `public_interface`.
    pub causality: Option<Causality>,
    /// `fixed` for an SBML quantity that is `constant`, `continuous` for
    /// one that is not.
    pub variability: Option<Variability>,
    /// The initial value as written: a number, or in CellML 2.0 the name
    /// of another variable.
    pub initial_value: Option<String>,
}
