use crate::{BuildSystem, Platform, PlatformNames, Target, Toolchain};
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
    /// The platforms the files read for this evaluation declare, which the
    /// build can be evaluated for in turn.
    pub platforms: PlatformNames,
    /// The platform this evaluation is for, when the build says both its
    /// operating system and its processor.
    pub configured: Option<Platform>,
    /// What the evaluation could not know about the machine and went on
    /// without, evaluating for a platform other than the machine's: each
    /// with where it was asked (a probe that failed, an assert that was
    /// not held to).
    pub unknown: Vec<String>,
}
