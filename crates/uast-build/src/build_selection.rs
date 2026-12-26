/// How a tree is to be read and what it is to build.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BuildSelection {
    /// The configured build directory, relative to the root; found when the
    /// loader knows how and there is only one.
    pub build_dir: Option<String>,
    /// Targets to build with their dependencies; the build's default targets
    /// when empty.
    pub targets: Vec<String>,
    /// Refuse generated sources that are not there yet instead of running
    /// the build's own steps for them.
    pub no_generate: bool,
    /// How many of the build's steps may run at once when generated sources
    /// are made; as many as the machine runs threads at once when not given.
    pub jobs: Option<usize>,
    /// Leave the tree as it is: where a build directory would be configured
    /// for the build, the build is read for it with the project's default
    /// arguments and nothing is written.
    pub read_only: bool,
}
