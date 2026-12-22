use crate::{GlobalInit, Linkage, ModuleId, StorageClass, Visibility};
use serde::{Deserialize, Serialize};

/// Semantic metadata attached to a [`Global`](crate::Global) in
/// [`Program::global_meta`](crate::Program::global_meta).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlobalMeta {
    #[serde(default)]
    pub module: Option<ModuleId>,
    #[serde(default)]
    pub visibility: Visibility,
    #[serde(default)]
    pub linkage: Linkage,
    #[serde(default)]
    pub storage: StorageClass,
    #[serde(default)]
    pub init_order: GlobalInit,
}
