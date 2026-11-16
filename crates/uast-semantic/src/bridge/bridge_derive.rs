use serde::{Deserialize, Serialize};

/// A derive operation supported by CXX for shared bridge types.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BridgeDerive {
    Clone,
    Debug,
    PartialEq,
    Eq,
}
