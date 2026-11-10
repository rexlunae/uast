//! A CellML model as a tree and as tables.

use serde::{Deserialize, Serialize};
use uast_core::Tree;

use crate::{CellmlVersion, DefinedUnit, ModelEquation, ModelIssue, ModelVariable};

/// A CellML document, read.
///
/// The tree is the XML tree with the elements CellML defines re-typed into
/// the `model` dialect; the tables list the units, components, variables
/// and equations in document order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CellmlDocument {
    pub tree: Tree,
    pub version: CellmlVersion,
    pub model_name: Option<String>,
    /// Units the model imports, defines, and in CellML 1.x defines inside
    /// its components, in document order.
    pub units: Vec<DefinedUnit>,
    /// The names of the components the model defines (not those it
    /// imports).
    pub components: Vec<String>,
    /// Each component's variables, scoped to the component.
    pub variables: Vec<ModelVariable>,
    pub equations: Vec<ModelEquation>,
    pub issues: Vec<ModelIssue>,
}
