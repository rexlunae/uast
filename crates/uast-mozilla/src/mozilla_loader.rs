use crate::build_graph::build_graph;
use crate::is_root;
use std::path::Path;
use uast_build::{BuildError, BuildGraph, BuildLoader, BuildSelection, BuildSystem};
use uast_core::{ProgressMark, ProgressPhase, ProgressSink};

/// Reads a configured Mozilla (`mach`) build through its export: the
/// `mozinfo.json` options, each directory's `backend.mk`, the global
/// configured flags in `config/autoconf.mk`, and the `dist_include` install
/// manifest.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MozillaLoader;

impl BuildLoader for MozillaLoader {
    fn system(&self) -> BuildSystem {
        BuildSystem::Mozilla
    }

    fn detect_root(&self, root: &Path) -> bool {
        is_root(root) || root.join("moz.build").is_file()
    }

    fn load(
        &self,
        root: &Path,
        selection: &BuildSelection,
        sink: &dyn ProgressSink,
    ) -> Result<BuildGraph, BuildError> {
        sink.phase_start(
            ProgressPhase::Build,
            &format!("read the configured Mozilla build under {}", root.display()),
        );
        let label = root.display().to_string();
        let guard = sink.task_start(ProgressPhase::Build, &label);
        let result = build_graph(root, selection, sink)
            .map_err(|error| BuildError::new(format!("{error:#}")));
        match &result {
            Ok(graph) => sink.outcome(
                ProgressMark::Done,
                &label,
                None,
                &format!("{} targets", graph.targets.len()),
            ),
            Err(error) => sink.outcome(ProgressMark::Failed, &label, None, &error.to_string()),
        }
        guard.finish();
        result
    }
}
