//! How a connector variable takes part in a connection.

use serde::{Deserialize, Serialize};

/// The `flow` or `stream` prefix of a Modelica component: connecting
/// sums flow variables to zero and mixes stream variables, where it sets
/// other variables equal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FlowPrefix {
    Flow,
    Stream,
}

impl FlowPrefix {
    /// The keyword.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Flow => "flow",
            Self::Stream => "stream",
        }
    }
}
