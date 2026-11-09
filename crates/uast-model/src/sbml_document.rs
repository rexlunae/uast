//! An SBML model as a tree and as tables.

use serde::{Deserialize, Serialize};
use uast_core::Tree;

use crate::{DefinedUnit, ModelEquation, ModelIssue, ModelVariable};

/// An SBML document, read.
///
/// The tree is the XML tree with the elements SBML defines re-typed into
/// the `model` dialect; the tables list the units, quantities and equations
/// in document order with SBML's defaults applied.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SbmlDocument {
    pub tree: Tree,
    pub level: u8,
    pub version: u8,
    /// The `model` element's `id`, when there is a model and it has one.
    pub model_id: Option<String>,
    pub units: Vec<DefinedUnit>,
    /// Compartments, species, parameters, and the local parameters of
    /// kinetic laws (scoped to their reaction).
    pub variables: Vec<ModelVariable>,
    pub equations: Vec<ModelEquation>,
    pub issues: Vec<ModelIssue>,
}
