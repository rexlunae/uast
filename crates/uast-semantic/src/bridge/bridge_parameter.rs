use crate::bridge::BridgeType;
use serde::{Deserialize, Serialize};

/// A parameter of a bridge's function.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BridgeParameter {
    pub name: String,
    pub value_type: BridgeType,
}
