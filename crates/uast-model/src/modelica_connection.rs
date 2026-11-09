//! A `connect` equation.

use serde::{Deserialize, Serialize};
use uast_core::NodeId;

/// One `connect(a, b)`: the two component references, without spaces.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelicaConnection {
    pub offset: u64,
    /// The full name of the class whose equations hold it.
    pub class: String,
    pub from: String,
    pub to: String,
    pub node: NodeId,
}
