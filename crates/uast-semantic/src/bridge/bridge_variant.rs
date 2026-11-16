use serde::{Deserialize, Serialize};

/// One variant of an enumeration a bridge shares.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BridgeVariant {
    /// Its name on the declaring side.
    pub name: String,
    /// Its name on the foreign side.
    pub foreign: String,
    /// Its value: the one written, or one more than the variant before.
    pub value: i128,
    /// The condition under which Rust includes this variant.
    pub condition: Option<String>,
}
