//! A Modelica file as a tree and as tables.

use serde::{Deserialize, Serialize};
use uast_core::Tree;

use crate::{ModelIssue, ModelicaClass, ModelicaComponent, ModelicaConnection};

/// A Modelica file, read to its class structure.
///
/// The tree keeps every byte as a token. Classes, components, equations and
/// connections are nodes of the `model` dialect; sections, clauses and
/// annotations are core nodes. Equations keep their expressions as tokens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelicaDocument {
    pub tree: Tree,
    /// The package the file's classes belong to: `within Modelica.Blocks;`.
    pub within: Option<String>,
    /// Every class, in document order, an enclosing one before those inside it.
    pub classes: Vec<ModelicaClass>,
    pub components: Vec<ModelicaComponent>,
    pub connections: Vec<ModelicaConnection>,
    /// The rules the file breaks, in document order.
    pub issues: Vec<ModelIssue>,
}
