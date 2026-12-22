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
}
