use crate::ModuleId;
use serde::{Deserialize, Serialize};

/// A symbol or module imported into a [`Module`](crate::Module).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModuleImport {
    /// Target module within this program, when internal.
    #[serde(default)]
    pub source_module: Option<ModuleId>,
    /// External module/package path, when outside this program.
    #[serde(default)]
    pub external_path: Option<String>,
    /// Specific symbol name imported; `None` imports the whole module or wildcard.
    #[serde(default)]
    pub symbol: Option<String>,
    /// Local alias under which the imported item is bound, if renamed.
    #[serde(default)]
    pub alias: Option<String>,
}
