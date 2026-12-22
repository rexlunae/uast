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
}
