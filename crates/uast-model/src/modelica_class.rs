//! A class a Modelica file defines.

use serde::{Deserialize, Serialize};
use uast_core::NodeId;

use crate::ModelicaRestriction;

/// One class definition, at any depth.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelicaClass {
    pub offset: u64,
    /// The full name: the `within` path, the enclosing classes, and its own.
    pub name: String,
    pub restriction: ModelicaRestriction,
    pub partial: bool,
    pub encapsulated: bool,
    /// The classes it extends, as written.
    pub extends: Vec<String>,
    pub node: NodeId,
}
