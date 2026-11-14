use crate::{tool_kind::ToolKind, value::Members};
use std::collections::BTreeMap;

/// A `toolchain("name") { ... }` definition.
#[derive(Debug, Clone, Default)]
pub(crate) struct ToolchainDef {
    /// Each tool it defines, with its `command` (empty when that is not
    /// a string).
    pub tools: BTreeMap<ToolKind, String>,
    /// Its `toolchain_args`: the build arguments it overrides.
    pub args: Members,
}
