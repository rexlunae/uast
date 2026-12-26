use crate::c_units::Units;
use crate::{FrontendError, FrontendInput};
use std::collections::BTreeMap;
use std::sync::Arc;
use uast_build::{BuildGraph, BuildSystem, PlatformNames, Target, TargetKind};
use uast_core::{ProgressPhase, ProgressSink};
use uast_preprocessor::Preprocessed;
use uast_rustgen::CConstant;

/// A build graph of one source unit, for a tree translated with no build
/// loader.
fn single_target_graph(path: &str) -> BuildGraph {
    let mut target = Target::new(TargetKind::SourceSet, "");
    target.sources = vec![path.to_string()];
    target.include_dirs = vec![".".to_string()];
    let mut targets = BTreeMap::new();
    targets.insert("//:unit".to_string(), target);
    BuildGraph {
        system: BuildSystem::Other("whole-tree".into()),
        build_dir: String::new(),
        targets,
        default_targets: vec!["//:unit".to_string()],
        toolchains: BTreeMap::new(),
        platforms: PlatformNames::default(),
        configured: None,
        unknown: Vec::new(),
    }
}

/// The translation units of the build `input` names, or of a synthetic
/// one-target build when the tree has no build graph.
pub(crate) fn units_for(input: &FrontendInput<'_>) -> Units {
    let path = input.path.to_string_lossy().into_owned();
    let graph = match input.context.graph {
        Some(graph) => Arc::new(graph.clone()),
        None => Arc::new(single_target_graph(&path)),
    };
    Units::new(input.context.root, graph)
}

/// The error a failed preprocessing gives, with the source path attached.
pub(crate) fn frontend_error(input: &FrontendInput<'_>, error: anyhow::Error) -> FrontendError {
    FrontendError::new(format!("{error:#}")).with_path(input.path)
}

/// Preprocesses `input` as its target compiles it, with the constants the
/// unit kept by name.
pub(crate) fn preprocess(
    input: &FrontendInput<'_>,
    sink: &dyn ProgressSink,
) -> Result<(Preprocessed, Vec<CConstant>), FrontendError> {
    let path = input.path.to_string_lossy().into_owned();
    let _task = sink.task_start(ProgressPhase::Translate, &format!("preprocess {path}"));
    let mut units = units_for(input);
    let preprocessed = units
        .preprocess(&path)
        .map_err(|e| frontend_error(input, e))?;
    let constants = units.constants(&preprocessed);
    Ok((preprocessed, constants))
}
