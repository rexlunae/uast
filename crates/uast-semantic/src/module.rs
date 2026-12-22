use crate::{ModuleId, ModuleImport, Visibility};
use serde::{Deserialize, Serialize};

/// A logical module, namespace, or package within a [`Program`](crate::Program).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Module {
    pub name: String,
    #[serde(default)]
    pub parent: Option<ModuleId>,
    #[serde(default)]
    pub visibility: Visibility,
    #[serde(default)]
    pub imports: Vec<ModuleImport>,
}
