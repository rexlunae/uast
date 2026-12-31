use crate::make_compile_commands;
use crate::make_graph::GraphBuilder;
use crate::make_parser::parse_makefile;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use uast_build::{
    BuildError, BuildGraph, BuildLoader, BuildSelection, BuildSystem, PlatformNames, absolute_from,
    graph_path, lexical_absolute,
};
use uast_core::{ProgressPhase, ProgressSink};

/// The Make build loader.
///
/// Reads the tree's `GNUmakefile`, `makefile` or `Makefile` rules
/// declaratively and enriches them with `compile_commands.json` when it is
/// present. Opaque shell recipes are refused with a diagnosis rather than
/// run.
#[derive(Debug, Clone, Copy, Default)]
pub struct MakeLoader;

impl MakeLoader {
    /// A loader that reads every Make project.
    pub fn new() -> Self {
        Self
    }
}

impl BuildLoader for MakeLoader {
    fn system(&self) -> BuildSystem {
        BuildSystem::Make
    }

    fn detect_root(&self, root: &Path) -> bool {
        if find_makefile(root).is_some() {
            return true;
        }
        if root.join("CMakeLists.txt").is_file() || root.join("CMakeCache.txt").is_file() {
            return false;
        }
        root.join("compile_commands.json").is_file() || has_compile_commands_child(root)
    }

    fn load(
        &self,
        root: &Path,
        selection: &BuildSelection,
        sink: &dyn ProgressSink,
    ) -> Result<BuildGraph, BuildError> {
        sink.phase_start(ProgressPhase::Build, "read the Make build");
        let root = lexical_absolute(root);
        let build_dir = resolve_build_dir(&root, selection);
        let has_compile_commands = [
            build_dir.join("compile_commands.json"),
            root.join("compile_commands.json"),
        ]
        .into_iter()
        .any(|path| path.is_file());
        let mut graph = if let Some(makefile) = find_makefile(&root) {
            match parse_makefile(&makefile, &root)
                .and_then(|file| GraphBuilder::build(&file, &root, &build_dir))
            {
                Ok(graph) => graph,
                Err(_) if has_compile_commands => empty_graph(&root, &build_dir),
                Err(error) => return Err(error),
            }
        } else {
            empty_graph(&root, &build_dir)
        };
        make_compile_commands::enrich(&root, &build_dir, &mut graph, sink)?;
        if graph.targets.is_empty() {
            return Err(BuildError::new(format!(
                "no Make targets were found in {}",
                root.display()
            )));
        }
        if graph.default_targets.is_empty() {
            graph.default_targets = graph.targets.keys().cloned().collect();
        }
        Ok(graph)
    }
}

fn empty_graph(root: &Path, build_dir: &Path) -> BuildGraph {
    BuildGraph {
        system: BuildSystem::Make,
        build_dir: graph_path(root, build_dir),
        targets: BTreeMap::new(),
        default_targets: Vec::new(),
        toolchains: BTreeMap::new(),
        platforms: PlatformNames::default(),
        configured: None,
        unknown: Vec::new(),
    }
}

fn find_makefile(root: &Path) -> Option<PathBuf> {
    for name in ["GNUmakefile", "makefile", "Makefile"] {
        let path = root.join(name);
        if path.is_file() {
            return Some(path);
        }
    }
    None
}

fn has_compile_commands_child(root: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(root) else {
        return false;
    };
    entries.filter_map(Result::ok).any(|entry| {
        let path = entry.path();
        path.is_dir() && path.join("compile_commands.json").is_file()
    })
}

fn resolve_build_dir(root: &Path, selection: &BuildSelection) -> PathBuf {
    if let Some(directory) = &selection.build_dir {
        return absolute_from(root, Path::new(directory));
    }
    if root.join("compile_commands.json").is_file() {
        return root.to_path_buf();
    }
    let Ok(entries) = std::fs::read_dir(root) else {
        return root.to_path_buf();
    };
    let mut candidates: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let path = entry.path();
            (path.is_dir() && path.join("compile_commands.json").is_file()).then_some(path)
        })
        .collect();
    candidates.sort();
    candidates
        .into_iter()
        .next()
        .unwrap_or_else(|| root.to_path_buf())
}
