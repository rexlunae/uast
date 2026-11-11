use crate::value::Members;
use std::collections::BTreeMap;

/// A `toolchain("name") { ... }` definition.
#[derive(Debug, Clone, Default)]
pub(crate) struct ToolchainDef {
    /// Each tool's `command`, by tool name (`cc`, `cxx`, ...).
    pub tools: BTreeMap<String, String>,
    /// Its `toolchain_args`: the build arguments it overrides.
    pub args: Members,
}
