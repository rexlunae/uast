use crate::{BuildGraph, Platform};

/// The build of one platform: the platform in the build system's names,
/// when the build names one, and what its build compiles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformGraph {
    /// The platform the graph was evaluated for, when the build names one.
    pub platform: Option<Platform>,
    /// The build evaluated for that platform.
    pub graph: BuildGraph,
}
