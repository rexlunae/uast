use crate::{
    BuildError, BuildGraph, BuildSelection, BuildSystem, Platform, PlatformBuilds, PlatformGraph,
};
use std::path::Path;
use uast_core::ProgressSink;

/// Reads one build system's files into a [`BuildGraph`].
pub trait BuildLoader {
    /// The build system this loader reads.
    fn system(&self) -> BuildSystem;

    /// Whether `root` is the root of a build this loader reads.
    fn detect_root(&self, root: &Path) -> bool;

    /// The build graph of the tree at `root`, read for `selection`.
    fn load(
        &self,
        root: &Path,
        selection: &BuildSelection,
        sink: &dyn ProgressSink,
    ) -> Result<BuildGraph, BuildError>;

    /// The builds of the tree at `root` evaluated for every platform its
    /// files name, and for each platform in `extra`.
    ///
    /// By default a loader evaluates one build, which [`BuildLoader::load`]
    /// reads, and reports it as the single platform the graph is configured
    /// for.
    fn platforms(
        &self,
        root: &Path,
        selection: &BuildSelection,
        extra: &[Platform],
        sink: &dyn ProgressSink,
    ) -> Result<PlatformBuilds, BuildError> {
        let _ = extra;
        let graph = self.load(root, selection, sink)?;
        let platform = graph.configured.clone();
        Ok(PlatformBuilds {
            graphs: vec![PlatformGraph { platform, graph }],
            not_translated: Vec::new(),
        })
    }
}
