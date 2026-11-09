//! One numbered instance of a STEP file.

use serde::{Deserialize, Serialize};
use uast_core::NodeId;

/// An instance, `#12 = ENTITY(…);`, as the document lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepInstance {
    /// Where the instance starts, in bytes.
    pub offset: u64,
    /// Its number, the `12` of `#12`.
    pub instance: u64,
    /// The entities it is an instance of, upper case: one for a simple
    /// instance, each part of a complex one, none for an instance a
    /// reference section says is in another file.
    pub entities: Vec<String>,
    /// Its `Instance` node.
    pub node: NodeId,
}
