use serde::{Deserialize, Serialize};

/// A file of the foreign side a bridge's declaration names as declaring
/// what that side defines (`include!("base/json/json_reader.h")`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BridgeInclude {
    /// The file, as written.
    pub file: String,
    /// Whether it is named as one of the system's (`include!(<memory>)`)
    /// rather than one of the program's.
    pub system: bool,
    /// The condition under which the declaring block includes this file.
    pub condition: Option<String>,
}
