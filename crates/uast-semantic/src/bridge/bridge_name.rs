use serde::{Deserialize, Serialize};

/// What a bridge's item is called on each side.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BridgeName {
    /// Its name on the declaring side (`rust_name`, or the name written).
    pub declaring: String,
    /// Its name on the foreign side (`cxx_name`, or the name written).
    pub foreign: String,
    /// The namespace it is in on the foreign side, outermost first: the
    /// item's own, or its block's, or the bridge's.
    pub namespace: Vec<String>,
}

impl BridgeName {
    /// The name on the foreign side with its namespace, joined as C++
    /// writes it (`base::rs_glue::decode`).
    pub fn foreign_path(&self) -> String {
        let mut path = self.namespace.join("::");
        if !path.is_empty() {
            path.push_str("::");
        }
        path.push_str(&self.foreign);
        path
    }
}
