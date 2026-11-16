use crate::bridge::BridgeType;
use serde::{Deserialize, Serialize};

/// A field of a record a bridge shares.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BridgeField {
    /// Its name on the declaring side.
    pub name: String,
    /// Its name on the foreign side.
    pub foreign: String,
    pub value_type: BridgeType,
    /// The condition under which Rust includes this field.
    pub condition: Option<String>,
}
