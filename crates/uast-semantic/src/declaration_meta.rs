use crate::{CallingConvention, FunctionEffects, Linkage, ModuleId, Visibility};
use serde::{Deserialize, Serialize};

/// Semantic metadata attached to a [`Declaration`](crate::Declaration) in
/// [`Program::declaration_meta`](crate::Program::declaration_meta).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeclarationMeta {
    #[serde(default)]
    pub module: Option<ModuleId>,
    #[serde(default)]
    pub visibility: Visibility,
    #[serde(default)]
    pub linkage: Linkage,
    #[serde(default)]
    pub calling_convention: CallingConvention,
    #[serde(default)]
    pub effects: FunctionEffects,
    /// The key naming the external symbol this declaration refers to,
    /// independent of the local name a unit gave it: equal keys in two
    /// units name the same function, so a merge can match a declaration
    /// with its definition by signature rather than by name.
    #[serde(default)]
    pub linkage_key: Option<String>,
}
