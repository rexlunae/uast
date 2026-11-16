use serde::{Deserialize, Serialize};

/// One of the two sides of a bridge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BridgeSide {
    /// The language the bridge's declaration is written in (Rust, for a
    /// `#[cxx::bridge]` module).
    Declaring,
    /// The other language (C++).
    Foreign,
}

impl BridgeSide {
    /// The other side.
    pub fn other(self) -> BridgeSide {
        match self {
            BridgeSide::Declaring => BridgeSide::Foreign,
            BridgeSide::Foreign => BridgeSide::Declaring,
        }
    }
}
