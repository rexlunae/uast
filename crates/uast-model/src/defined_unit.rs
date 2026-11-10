//! A unit an SBML or CellML model defines.

use serde::{Deserialize, Serialize};
use uast_core::Dimension;

/// A unit a model defines by name: an SBML `unitDefinition` or a CellML
/// `units`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefinedUnit {
    /// Byte offset of the defining element.
    pub offset: u64,
    pub name: String,
    /// The CellML component the unit is defined in, `None` for a unit of the
    /// whole model.
    pub scope: Option<String>,
    /// The dimension the unit's parts multiply to; `None` when a part is
    /// not defined, has an exponent that is not a whole number, or is a
    /// CellML base unit the model introduces.
    pub dimension: Option<Dimension>,
}
