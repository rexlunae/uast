use crate::{
    CallingConvention, EvaluationOrder, FunctionEffects, LifetimeRelation, Linkage, ModuleId,
    TypeParameter, Visibility,
};
use serde::{Deserialize, Serialize};

/// Semantic metadata attached to a [`Function`](crate::Function) in
/// [`Program::function_meta`](crate::Program::function_meta).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FunctionMeta {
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
    #[serde(default)]
    pub type_parameters: Vec<TypeParameter>,
    #[serde(default)]
    pub lifetimes: Vec<LifetimeRelation>,
    #[serde(default)]
    pub variadic: bool,
    #[serde(default)]
    pub evaluation_order: EvaluationOrder,
    /// The key naming the external symbol this function defines,
    /// independent of the local name the unit gave it: equal keys in two
    /// units name the same function, so a merge can match one unit's
    /// declaration with this definition by signature rather than by name.
    #[serde(default)]
    pub linkage_key: Option<String>,
}
