use crate::{BuildSystem, Target, Toolchain};
use std::collections::BTreeMap;

/// What a build would build: its targets, by label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildGraph {
    /// The build system it was read from.
    pub system: BuildSystem,
    /// The build directory, relative to the root.
    pub build_dir: String,
    /// Every target of the build, by label.
    pub targets: BTreeMap<String, Target>,
    /// The targets the build makes when asked for nothing in particular.
    pub default_targets: Vec<String>,
    /// Each toolchain's compile commands, by label.
    pub toolchains: BTreeMap<String, Toolchain>,
}
