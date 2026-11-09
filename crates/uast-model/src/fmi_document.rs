//! A model description as a tree and as tables.

use serde::{Deserialize, Serialize};
use uast_core::Tree;

use crate::{FmiIssue, FmiTypeDefinition, FmiUnit, FmiVariable, FmiVersion};

/// An FMI model description (`modelDescription.xml`), read.
///
/// The tree is the XML tree with the elements FMI defines re-typed into the
/// `model` dialect; the tables list the units, type definitions and
/// variables in document order with FMI's defaults applied.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FmiDocument {
    pub tree: Tree,
    pub version: FmiVersion,
    pub model_name: Option<String>,
    pub units: Vec<FmiUnit>,
    pub type_definitions: Vec<FmiTypeDefinition>,
    pub variables: Vec<FmiVariable>,
    pub issues: Vec<FmiIssue>,
}
