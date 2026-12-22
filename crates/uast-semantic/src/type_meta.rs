use crate::{
    LifetimeId, ModuleId, ObjectModel, RecordLayout, TextFormat, ThreadSafety, TypeId,
    TypeParameter, Visibility,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Semantic metadata attached to a [`TypeDefinition`](crate::TypeDefinition) in
/// [`Program::type_meta`](crate::Program::type_meta).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypeMeta {
    #[serde(default)]
    pub module: Option<ModuleId>,
    #[serde(default)]
    pub visibility: Visibility,
    #[serde(default)]
    pub type_parameters: Vec<TypeParameter>,
    #[serde(default)]
    pub lifetimes: Vec<LifetimeId>,
    #[serde(default)]
    pub record_layout: RecordLayout,
    /// Bit-widths of bitfield record fields, keyed by field name.
    #[serde(default)]
    pub bitfields: BTreeMap<String, u16>,
    /// Base classes or super-interfaces of this type.
    #[serde(default)]
    pub super_types: Vec<TypeId>,
    #[serde(default)]
    pub object_model: ObjectModel,
    /// Explicit character encoding for a [`Run`](crate::TypeDefinition::Run),
    /// independent of NUL-termination.
    #[serde(default)]
    pub text_format: Option<TextFormat>,
    #[serde(default)]
    pub thread_safe: Option<ThreadSafety>,
}
