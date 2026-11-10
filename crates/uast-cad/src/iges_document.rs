//! An IGES file read into the cad dialect.

use serde::{Deserialize, Serialize};
use uast_core::Tree;

use crate::{CadIssue, IgesEntry, IgesGlobal};

/// An IGES file: its tree, its start text, its global parameters, its
/// directory entries, and the rules it breaks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IgesDocument {
    pub tree: Tree,
    /// The start section's text, one line per line with trailing spaces removed.
    pub start: Vec<String>,
    pub global: IgesGlobal,
    pub entries: Vec<IgesEntry>,
    /// In file order.
    pub issues: Vec<CadIssue>,
}
