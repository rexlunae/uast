use crate::cmake_extractor::CmakeExtractor;
use crate::codemodel::Codemodel;
use crate::compile_commands_enrich;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use uast_build::{
    BuildError, BuildGraph, BuildLoader, BuildSelection, BuildSystem, PlatformNames, absolute_from,
    graph_path, lexical_absolute,
};
use uast_core::{ProgressPhase, ProgressSink};

/// The CMake build loader.
///
/// Reads the File API codemodel when the build wrote one, otherwise the
/// project's declarative `CMakeLists.txt` files, and enriches either with
/// `compile_commands.json` when it is present.
#[derive(Debug, Clone, Copy, Default)]
pub struct CMakeLoader;

impl CMakeLoader {
    /// A loader that reads every CMake project.
    pub fn new() -> Self {
        Self
    }
}

impl BuildLoader for CMakeLoader {
    fn system(&self) -> BuildSystem {
        BuildSystem::CMake
    }

    fn detect_root(&self, root: &Path) -> bool {
        root.join("CMakeLists.txt").is_file()
            || root.join("CMakeCache.txt").is_file()
            || root.join(".cmake/api/v1").is_dir()
    }

    fn load(
        &self,
        root: &Path,
        selection: &BuildSelection,
        sink: &dyn ProgressSink,
    ) -> Result<BuildGraph, BuildError> {
        sink.phase_start(ProgressPhase::Build, "read the CMake build");
        let root = lexical_absolute(root);
        let build_dir = resolve_build_dir(&root, selection);
        let targets = if let Some(model) = Codemodel::load(&build_dir, &root)? {
            model.targets
        } else if root.join("CMakeLists.txt").is_file() {
            CmakeExtractor::extract(&root, &build_dir)?
        } else {
            BTreeMap::new()
        };
        let mut graph = BuildGraph {
            system: BuildSystem::CMake,
            build_dir: graph_path(&root, &build_dir),
            targets,
            default_targets: Vec::new(),
            toolchains: BTreeMap::new(),
            platforms: PlatformNames::default(),
            configured: None,
            unknown: Vec::new(),
        };
        compile_commands_enrich::enrich(&root, &build_dir, &mut graph, sink)?;
        if graph.targets.is_empty() {
            return Err(BuildError::new(format!(
                "no CMake targets were found in {}",
                root.display()
            )));
        }
        graph.default_targets = graph.targets.keys().cloned().collect();
        Ok(graph)
    }
}

fn resolve_build_dir(root: &Path, selection: &BuildSelection) -> PathBuf {
    if let Some(directory) = &selection.build_dir {
        return absolute_from(root, Path::new(directory));
    }
    if root.join("CMakeCache.txt").is_file()
        || root.join("compile_commands.json").is_file()
        || root.join(".cmake/api/v1/reply").is_dir()
    {
        return root.to_path_buf();
    }
    let Ok(entries) = std::fs::read_dir(root) else {
        return root.to_path_buf();
    };
    let mut candidates: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let path = entry.path();
            if !path.is_dir() {
                return None;
            }
            let is_build = path.join("CMakeCache.txt").is_file()
                || path.join("compile_commands.json").is_file()
                || path.join(".cmake/api/v1/reply").is_dir()
                || path.join("reply").is_dir();
            is_build.then_some(path)
        })
        .collect();
    candidates.sort();
    candidates
        .into_iter()
        .next()
        .unwrap_or_else(|| root.to_path_buf())
}
