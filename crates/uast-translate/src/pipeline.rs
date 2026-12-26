use crate::{
    BuildLoaderRegistry, CopyEntry, Disposition, EmittedFile, FileContext, FileCoverage, FileRole,
    FrontendInput, FrontendRegistry, LoweredUnit, TranslateError, TranslateRequest,
    TranslationOutcome,
};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use uast_build::{BuildGraph, Target, discover};
use uast_core::{ProgressMark, ProgressPhase, ProgressSink};
use uast_rustgen::{compile_program, render_crate};
use uast_semantic::Program;

/// Translates the tree named by `request`, dispatching only through the
/// registries `frontends` and `loaders`.
///
/// Every source file is classified before anything is emitted. A refusal
/// reports every reason found — an unsupported language file beside a
/// lowering error returns both — and leaves the output directory untouched.
pub fn translate(
    request: &TranslateRequest,
    frontends: &FrontendRegistry,
    loaders: &BuildLoaderRegistry,
    sink: &dyn ProgressSink,
) -> Result<TranslationOutcome, TranslateError> {
    let graph = read_build(request, loaders, sink)?;
    let files = collect_files(&request.root, graph.as_ref(), &request.output)?;

    sink.phase_start(
        ProgressPhase::Translate,
        &format!("lower {} source files", files.len()),
    );
    sink.ready(files.len() as u64);

    let mut coverage = FileCoverage::new();
    let mut copies = Vec::new();
    let mut units: Vec<LoweredUnit> = Vec::new();
    let mut notes = Vec::new();
    let mut messages = Vec::new();
    let mut unsupported = Vec::new();

    for (path, target) in &files {
        let label = path.display().to_string();
        let task = sink.task_start(ProgressPhase::Translate, &label);
        let context = FileContext::new(&request.root, graph.as_ref(), *target);
        let Some((frontend, role)) = frontends.resolve(path, &context) else {
            unsupported.push(path.clone());
            coverage.record(path.clone(), Disposition::Unsupported);
            sink.outcome(
                ProgressMark::Skipped,
                &label,
                None,
                "no registered frontend handles this language",
            );
            task.finish();
            continue;
        };

        match role {
            FileRole::CompiledUnit | FileRole::IncludedHeader => {
                let source_path = request.root.join(path);
                match std::fs::read_to_string(&source_path) {
                    Err(error) => {
                        let message = format!("{}: cannot read source: {error}", path.display());
                        messages.push(message.clone());
                        coverage.record(path.clone(), Disposition::Unsupported);
                        sink.outcome(ProgressMark::Failed, &label, None, &message);
                    }
                    Ok(source) => {
                        let input = FrontendInput::new(path, &source, &context, &request.options);
                        match frontend.lower(&input, sink) {
                            Ok(unit) => {
                                notes.extend(unit.notes.iter().cloned());
                                units.push(unit);
                                coverage.record(path.clone(), Disposition::Translated);
                                sink.outcome(ProgressMark::Done, &label, None, "lowered");
                            }
                            Err(error) => {
                                let message = if error.path().is_some() {
                                    error.to_string()
                                } else {
                                    format!("{}: {error}", path.display())
                                };
                                messages.push(message.clone());
                                coverage.record(path.clone(), Disposition::Unsupported);
                                sink.outcome(ProgressMark::Failed, &label, None, &message);
                            }
                        }
                    }
                }
            }
            FileRole::PassthroughRust | FileRole::Asset => {
                copies.push(CopyEntry::new(
                    request.root.join(path),
                    path.to_string_lossy().to_string(),
                ));
                coverage.record(path.clone(), Disposition::Copied);
                sink.outcome(ProgressMark::Done, &label, None, "copied");
            }
            FileRole::Ignored => {
                coverage.record(path.clone(), Disposition::Ignored);
                sink.outcome(ProgressMark::Skipped, &label, None, "ignored");
            }
        }
        task.finish();
    }

    if !unsupported.is_empty() || !messages.is_empty() {
        return Err(TranslateError::from_parts(messages, unsupported));
    }
    if units.is_empty() {
        return Err(TranslateError::new(
            "no source file was lowered into a Rust crate",
        ));
    }

    sink.phase_start(ProgressPhase::Merge, "combine lowered units");
    let (program, exported, entry) = merge_units(&units);
    let package = package_name(request);
    sink.phase_start(
        ProgressPhase::Generate,
        &format!("emit Cargo crate {package}"),
    );
    let task = sink.task_start(ProgressPhase::Generate, &package);

    let tree = match compile_program(&program, &exported, entry.as_deref(), &package) {
        Ok(tree) => tree,
        Err(error) => {
            let message = format!("{package}: {error}");
            sink.outcome(ProgressMark::Failed, &package, None, &message);
            task.finish();
            return Err(TranslateError::new(message));
        }
    };
    let rendered = match render_crate(&tree) {
        Ok(files) => files,
        Err(error) => {
            let message = format!("rendering {package}: {error}");
            sink.outcome(ProgressMark::Failed, &package, None, &message);
            task.finish();
            return Err(TranslateError::new(message));
        }
    };
    let emitted: Vec<EmittedFile> = rendered
        .into_iter()
        .map(|(path, contents)| EmittedFile::new(path, contents))
        .collect();

    if let Err(error) = write_output(request, &emitted, &copies) {
        let message = error.to_string();
        sink.outcome(ProgressMark::Failed, &package, None, &message);
        task.finish();
        return Err(error);
    }

    let detail = format!("{} files emitted", emitted.len());
    let outcome = TranslationOutcome {
        package: package.clone(),
        emitted,
        copies,
        coverage,
        notes,
    };
    sink.outcome(ProgressMark::Done, &package, None, &detail);
    task.finish();
    Ok(outcome)
}

/// Reads the tree's build through the first registered loader that
/// recognizes its root, or refuses with what discovery found.
fn read_build(
    request: &TranslateRequest,
    loaders: &BuildLoaderRegistry,
    sink: &dyn ProgressSink,
) -> Result<Option<BuildGraph>, TranslateError> {
    sink.phase_start(
        ProgressPhase::Build,
        &format!("resolve the build in {}", request.root.display()),
    );
    if let Some(loader) = loaders.loader_for(&request.root) {
        let system = loader.system();
        let label = system.to_string();
        let task = sink.task_start(ProgressPhase::Build, &label);
        match loader.load(&request.root, &request.selection, sink) {
            Ok(graph) => {
                sink.outcome(ProgressMark::Done, &label, None, "read build graph");
                task.finish();
                return Ok(Some(graph));
            }
            Err(error) => {
                let message = format!("failed to read the {system} build: {error}");
                sink.outcome(ProgressMark::Failed, &label, None, &message);
                task.finish();
                return Err(TranslateError::new(message));
            }
        }
    }

    let discovered = discover(&request.root).map_err(|error| {
        TranslateError::new(format!(
            "cannot read source tree {}: {error}",
            request.root.display()
        ))
    })?;
    if !discovered.is_empty() {
        let systems: Vec<String> = {
            let mut names: Vec<String> = discovered
                .iter()
                .map(|file| file.system.to_string())
                .collect();
            names.sort();
            names.dedup();
            names
        };
        let examples: Vec<String> = discovered
            .iter()
            .take(3)
            .map(|file| format!("{} ({})", file.path.display(), file.system))
            .collect();
        return Err(TranslateError::new(format!(
            "no loader is registered for the build system(s) found: {}; build files: {}",
            systems.join(", "),
            examples.join(", ")
        )));
    }
    if request.options.whole_tree {
        sink.outcome(
            ProgressMark::Skipped,
            "build",
            None,
            "no build file; translating the whole tree",
        );
        return Ok(None);
    }
    Err(TranslateError::new(format!(
        "no build file was found in {}; set TranslateOptions::whole_tree to true to translate \
         the whole tree",
        request.root.display()
    )))
}

/// The source files to translate, each with the target that names it when a
/// build graph does.
fn collect_files<'a>(
    root: &Path,
    graph: Option<&'a BuildGraph>,
    output: &Path,
) -> Result<Vec<(PathBuf, Option<&'a Target>)>, TranslateError> {
    if let Some(graph) = graph {
        let mut found: BTreeMap<PathBuf, Option<&'a Target>> = BTreeMap::new();
        for target in graph.targets.values() {
            for source in target.sources.iter().chain(&target.public) {
                found.entry(PathBuf::from(source)).or_insert(Some(target));
            }
        }
        if found.is_empty() {
            return Err(TranslateError::new(format!(
                "the {} build graph names no source files",
                graph.system
            )));
        }
        return Ok(found.into_iter().collect());
    }
    let files = walk_tree(root, output)?;
    Ok(files.into_iter().map(|path| (path, None)).collect())
}

/// Every regular file under `root`, relative to it, skipping version
/// control directories and the output directory.
fn walk_tree(root: &Path, output: &Path) -> Result<Vec<PathBuf>, TranslateError> {
    let mut files = Vec::new();
    let mut pending = vec![PathBuf::new()];
    while let Some(relative) = pending.pop() {
        let dir = root.join(&relative);
        let entries = std::fs::read_dir(&dir).map_err(|error| {
            TranslateError::new(format!("cannot read directory {}: {error}", dir.display()))
        })?;
        for entry in entries {
            let entry = entry.map_err(|error| {
                TranslateError::new(format!("cannot read directory {}: {error}", dir.display()))
            })?;
            let name = entry.file_name();
            let path = relative.join(&name);
            let full = root.join(&path);
            if full == output {
                continue;
            }
            let file_type = entry.file_type().map_err(|error| {
                TranslateError::new(format!(
                    "cannot read metadata for {}: {error}",
                    full.display()
                ))
            })?;
            if file_type.is_dir() {
                if !matches!(name.to_str(), Some(".git" | ".hg" | ".svn" | ".jj")) {
                    pending.push(path);
                }
            } else if file_type.is_file() {
                files.push(path);
            }
        }
    }
    files.sort();
    Ok(files)
}

/// Combines the lowered units into one semantic program, its exported
/// functions and its entry point.
fn merge_units(units: &[LoweredUnit]) -> (Program, HashSet<String>, Option<String>) {
    let mut program = Program::default();
    let mut exported = HashSet::new();
    let mut entry = None;
    for unit in units {
        let source = &unit.program;
        program.functions.extend(source.functions.iter().cloned());
        program.body.extend(source.body.iter().cloned());
        program
            .declarations
            .extend(source.declarations.iter().cloned());
        program.types.extend(source.types.iter().cloned());
        program.globals.extend(source.globals.iter().cloned());
        program
            .claims
            .exported
            .extend(source.claims.exported.iter().cloned());
        program.claims.targets.extend(
            source
                .claims
                .targets
                .iter()
                .map(|(name, targets)| (name.clone(), targets.clone())),
        );
        program.claims.locals.extend(
            source
                .claims
                .locals
                .iter()
                .map(|(name, locals)| (name.clone(), locals.clone())),
        );
        program.claims.fields.extend(
            source
                .claims
                .fields
                .iter()
                .map(|(id, fields)| (*id, fields.clone())),
        );
        program.claims.roles.extend(
            source
                .claims
                .roles
                .iter()
                .map(|(name, role)| (name.clone(), *role)),
        );
        program
            .claims
            .constants
            .extend(source.claims.constants.iter().cloned());
        program.claims.text = source.claims.text.clone();
        program.claims.dispatchers.extend(
            source
                .claims
                .dispatchers
                .iter()
                .map(|(name, dispatcher)| (name.clone(), dispatcher.clone())),
        );
        program.claims.tagged.extend(
            source
                .claims
                .tagged
                .iter()
                .map(|(id, tagged)| (*id, tagged.clone())),
        );
        program
            .claims
            .referring
            .extend(source.claims.referring.iter().cloned());
        program.members.extend(source.members.iter().cloned());
        program
            .implementations
            .extend(source.implementations.iter().cloned());
        program.target_layout = source.target_layout;
        program.modules.extend(source.modules.iter().cloned());
        program.function_meta.extend(
            source
                .function_meta
                .iter()
                .map(|(name, meta)| (name.clone(), meta.clone())),
        );
        program.type_meta.extend(
            source
                .type_meta
                .iter()
                .map(|(id, meta)| (*id, meta.clone())),
        );
        program.global_meta.extend(
            source
                .global_meta
                .iter()
                .map(|(name, meta)| (name.clone(), meta.clone())),
        );
        program.declaration_meta.extend(
            source
                .declaration_meta
                .iter()
                .map(|(name, meta)| (name.clone(), meta.clone())),
        );
        exported.extend(unit.exported.iter().cloned());
        if entry.is_none() {
            entry = unit.entry.clone();
        }
    }
    (program, exported, entry)
}

/// The Cargo package name the emitted crate takes.
fn package_name(request: &TranslateRequest) -> String {
    let raw = if request.package.trim().is_empty() {
        request
            .root
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("translated")
    } else {
        request.package.as_str()
    };
    let mut name = String::with_capacity(raw.len());
    for character in raw.chars() {
        if character.is_ascii_alphanumeric() || matches!(character, '-' | '_') {
            name.push(character);
        } else {
            name.push('_');
        }
    }
    if name.is_empty() {
        "translated".to_string()
    } else {
        name
    }
}

/// Writes the emitted crate files and copied files under the request's
/// output directory.
fn write_output(
    request: &TranslateRequest,
    emitted: &[EmittedFile],
    copies: &[CopyEntry],
) -> Result<(), TranslateError> {
    std::fs::create_dir_all(&request.output).map_err(|error| {
        TranslateError::new(format!(
            "cannot create output directory {}: {error}",
            request.output.display()
        ))
    })?;
    for file in emitted {
        let path = request.output.join(&file.path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| {
                TranslateError::new(format!(
                    "cannot create directory {}: {error}",
                    parent.display()
                ))
            })?;
        }
        std::fs::write(&path, &file.contents).map_err(|error| {
            TranslateError::new(format!("cannot write {}: {error}", path.display()))
        })?;
    }
    for copy in copies {
        let destination = request.output.join(&copy.destination);
        if let Some(parent) = destination.parent() {
            std::fs::create_dir_all(parent).map_err(|error| {
                TranslateError::new(format!(
                    "cannot create directory {}: {error}",
                    parent.display()
                ))
            })?;
        }
        std::fs::copy(&copy.source, &destination).map_err(|error| {
            TranslateError::new(format!(
                "cannot copy {} to {}: {error}",
                copy.source.display(),
                destination.display()
            ))
        })?;
    }
    Ok(())
}
