//! A choice the reader made between readings of a piece of notation.

use serde::{Deserialize, Serialize};
use uast_core::NodeId;

use crate::Reading;

/// A piece of notation with more than one reading, the reading taken, and the
/// readings rejected. A reader that chose silently would hide the very cases a
/// consumer most needs to check, so every such choice is recorded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ambiguity {
    node: Option<NodeId>,
    chosen: Reading,
    rejected: Vec<Reading>,
}

impl Ambiguity {
    /// A choice of `chosen` over `rejected` for the notation at `node`.
    pub fn new(node: Option<NodeId>, chosen: Reading, rejected: Vec<Reading>) -> Self {
        Self {
            node,
            chosen,
            rejected,
        }
    }

    /// The layout node whose reading was chosen.
    pub fn node(&self) -> Option<NodeId> {
        self.node
    }

    /// The reading taken.
    pub fn chosen(&self) -> Reading {
        self.chosen
    }

    /// The readings rejected.
    pub fn rejected(&self) -> &[Reading] {
        &self.rejected
    }
}
