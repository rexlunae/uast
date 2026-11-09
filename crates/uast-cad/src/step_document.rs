//! A STEP file read into the cad dialect.

use serde::{Deserialize, Serialize};
use uast_core::Tree;

use crate::{CadIssue, StepHeader, StepInstance, StepSchema};

/// A STEP file (ISO 10303-21): its tree, what its header says, its
/// instances in file order, and the rules it breaks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepDocument {
    pub tree: Tree,
    pub header: StepHeader,
    /// The first schema in `FILE_SCHEMA`, when it is one this reader knows.
    pub schema: Option<StepSchema>,
    pub instances: Vec<StepInstance>,
    /// In file order.
    pub issues: Vec<CadIssue>,
}

impl StepDocument {
    /// The first instance with a number, if the file declares it.
    pub fn instance(&self, number: u64) -> Option<&StepInstance> {
        self.instances
            .iter()
            .find(|instance| instance.instance == number)
    }
}
