use crate::unit_ownership::UnitOwnership;
use crate::{
    BuildLoaderRegistry, CopyEntry, Disposition, EmittedFile, FileContext, FileCoverage, FileRole,
    FrontendInput, FrontendRegistry, LoweredUnit, LoweringMode, ProgramLinker, TranslateError,
    TranslateRequest, TranslationOutcome, WorkspacePlan,
};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use uast_build::{BuildGraph, BuildSelection, Target, discover};
use uast_core::{ProgressMark, ProgressPhase, ProgressSink};
use uast_rustgen::render_crate;
use uast_semantic::{
    Argument, CallingConvention, Declaration, DeclarationKind, Expression, ExpressionKind,
    Function, FunctionEffects, Linkage, Parameter, Place, Program, Projection, Statement,
    TargetLayout, TextEncodings, TypeDefinition, TypeId, ValueType,
};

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
    let files = collect_files(
        &request.root,
        graph.as_ref(),
        &request.output,
        &request.selection,
    )?;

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

    let source_paths: Vec<PathBuf> = files.iter().map(|(path, _)| path.clone()).collect();
    for (path, target) in &files {
        let label = path.display().to_string();
        let task = sink.task_start(ProgressPhase::Translate, &label);
        let context =
            FileContext::new(&request.root, graph.as_ref(), *target).with_sources(&source_paths);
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

    let package = package_name(request);
    if let Some(dynamic) = units.iter().find(|unit| unit.mode == LoweringMode::Dynamic) {
        let language = dynamic.language.clone();
        let frontend = frontends
            .frontends()
            .iter()
            .find(|frontend| frontend.language() == language)
            .ok_or_else(|| {
                TranslateError::new(format!(
                    "no registered frontend can emit dynamic {language} units"
                ))
            })?;
        let dynamic_units: Vec<LoweredUnit> = units
            .iter()
            .filter(|unit| unit.mode == LoweringMode::Dynamic)
            .cloned()
            .collect();
        if dynamic_units.len() != units.len() {
            return Err(TranslateError::new(
                "a crate mixing static and dynamic frontend units is not supported yet",
            ));
        }
        let emitted = match frontend.emit_dynamic(&dynamic_units, &package, &request.options) {
            Ok(Some(files)) => files,
            Ok(None) => {
                return Err(TranslateError::new(format!(
                    "the {language} frontend emitted no dynamic crate"
                )));
            }
            Err(error) => return Err(TranslateError::new(error.to_string())),
        };
        sink.phase_start(
            ProgressPhase::Generate,
            &format!("emit dynamic Cargo crate {package}"),
        );
        let task = sink.task_start(ProgressPhase::Generate, &package);
        if let Err(error) = write_output(request, &emitted, &copies) {
            let message = error.to_string();
            sink.outcome(ProgressMark::Failed, &package, None, &message);
            task.finish();
            return Err(error);
        }
        let detail = format!("{} files emitted (dynamic runtime)", emitted.len());
        let outcome = TranslationOutcome {
            package: package.clone(),
            emitted,
            copies,
            coverage,
            notes,
        };
        sink.outcome(ProgressMark::Done, &package, None, &detail);
        task.finish();
        return Ok(outcome);
    }
    if units.is_empty() {
        if !copies.is_empty() {
            write_output(request, &[], &copies)?;
        }
        let outcome = TranslationOutcome {
            package: package.clone(),
            emitted: Vec::new(),
            copies,
            coverage,
            notes,
        };
        sink.outcome(
            ProgressMark::Skipped,
            &package,
            None,
            "no source files to lower",
        );
        return Ok(outcome);
    }

    let mut plan = match graph.as_ref() {
        Some(graph) => {
            let selected = selected_labels(graph, &request.selection)?;
            WorkspacePlan::from_build_graph_selected(graph, &selected)
        }
        None => WorkspacePlan::single(package.clone()),
    };
    let unit_paths: Vec<PathBuf> = units.iter().map(|unit| unit.path.clone()).collect();
    plan.retain_crates_with_sources(&unit_paths);
    if plan.crates.len() == 1 {
        plan.set_single_crate_name(package.clone());
        plan.crates[0].dependencies.clear();
    }
    sink.phase_start(ProgressPhase::Merge, "link lowered units");
    let linked = match ProgramLinker::new(plan).link(&units) {
        Ok(linked) => linked,
        Err(error) => {
            let message = error.to_string();
            sink.outcome(ProgressMark::Failed, "link", None, &message);
            return Err(error);
        }
    };
    let multi = linked.crates.len() > 1;
    let generate = if multi {
        format!("emit Cargo workspace {package}")
    } else {
        format!("emit Cargo crate {package}")
    };
    sink.phase_start(ProgressPhase::Generate, &generate);
    let task = sink.task_start(ProgressPhase::Generate, &package);

    let mut emitted: Vec<EmittedFile> = Vec::new();
    if multi {
        let members: Vec<String> = linked
            .crates
            .iter()
            .map(|krate| format!("{:?}", krate.name))
            .collect();
        emitted.push(EmittedFile::new(
            "Cargo.toml",
            format!(
                "[workspace]\nresolver = \"3\"\nmembers = [{}]\n",
                members.join(", ")
            ),
        ));
    }
    for krate in &linked.crates {
        let tree = match krate.tree() {
            Ok(tree) => tree,
            Err(error) => {
                let message = format!("{}: {error}", krate.name);
                sink.outcome(ProgressMark::Failed, &package, None, &message);
                task.finish();
                return Err(TranslateError::new(message));
            }
        };
        let rendered = match render_crate(&tree) {
            Ok(files) => files,
            Err(error) => {
                let message = format!("rendering {}: {error}", krate.name);
                sink.outcome(ProgressMark::Failed, &package, None, &message);
                task.finish();
                return Err(TranslateError::new(message));
            }
        };
        for (path, contents) in rendered {
            let path = if multi {
                format!("{}/{path}", krate.name)
            } else {
                path
            };
            emitted.push(EmittedFile::new(path, contents));
        }
    }
    if let Err(error) = normalize_emitted(&mut emitted) {
        let message = error.to_string();
        sink.outcome(ProgressMark::Failed, &package, None, &message);
        task.finish();
        return Err(error);
    }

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
    let excluded_output = output_relative_to_root(&request.root, &request.output);
    let discovered: Vec<_> = discovered
        .into_iter()
        .filter(|file| match &excluded_output {
            Some(prefix) => !file.path.starts_with(prefix),
            None => true,
        })
        .collect();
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
    selection: &BuildSelection,
) -> Result<Vec<(PathBuf, Option<&'a Target>)>, TranslateError> {
    if let Some(graph) = graph {
        let mut found: BTreeMap<PathBuf, Option<&'a Target>> = BTreeMap::new();
        for target in selected_targets(graph, selection)? {
            for source in target.sources.iter().chain(&target.public) {
                let normalized = normalize_relative(Path::new(source)).map_err(|reason| {
                    TranslateError::new(format!(
                        "the {} build graph names an invalid source path {source:?}: {reason}",
                        graph.system
                    ))
                })?;
                found.entry(normalized).or_insert(Some(target));
            }
        }
        if found.is_empty() {
            return Err(TranslateError::new(format!(
                "the {} build graph names no source files in the selected targets",
                graph.system
            )));
        }
        return Ok(found.into_iter().collect());
    }
    let files = walk_tree(root, output)?;
    Ok(files.into_iter().map(|path| (path, None)).collect())
}

/// The selected targets of `graph` (or its default targets when none are
/// selected) and their dependency closure, in sorted target-label order.
fn selected_targets<'a>(
    graph: &'a BuildGraph,
    selection: &BuildSelection,
) -> Result<Vec<&'a Target>, TranslateError> {
    let closure = selected_labels(graph, selection)?;
    Ok(closure
        .into_iter()
        .filter_map(|label| graph.targets.get(&label))
        .collect())
}

/// The selected targets of `graph` (or its default targets when none are
/// selected) and their dependency closure, as target labels.
fn selected_labels(
    graph: &BuildGraph,
    selection: &BuildSelection,
) -> Result<BTreeSet<String>, TranslateError> {
    let roots: Vec<&str> = if selection.targets.is_empty() {
        graph.default_targets.iter().map(String::as_str).collect()
    } else {
        selection.targets.iter().map(String::as_str).collect()
    };
    if roots.is_empty() {
        return Err(TranslateError::new(format!(
            "the {} build graph names no targets to translate",
            graph.system
        )));
    }
    let mut pending: Vec<String> = Vec::new();
    for root in roots {
        if !graph.targets.contains_key(root) {
            return Err(TranslateError::new(format!(
                "the {} build graph has no target named {root:?}",
                graph.system
            )));
        }
        pending.push(root.to_string());
    }
    let mut closure: BTreeSet<String> = BTreeSet::new();
    while let Some(label) = pending.pop() {
        if !closure.insert(label.clone()) {
            continue;
        }
        let target = graph.targets.get(&label).ok_or_else(|| {
            TranslateError::new(format!(
                "the {} build graph has no target named {label:?}",
                graph.system
            ))
        })?;
        for dependency in target
            .public_deps
            .iter()
            .chain(&target.deps)
            .chain(&target.gen_deps)
            .chain(&target.data_deps)
            .chain(&target.validations)
        {
            if !graph.targets.contains_key(dependency) {
                return Err(TranslateError::new(format!(
                    "the {} target {label:?} depends on unknown target {dependency:?}",
                    graph.system
                )));
            }
            if !closure.contains(dependency) {
                pending.push(dependency.clone());
            }
        }
    }
    Ok(closure)
}

/// Every regular file under `root`, relative to it, skipping version
/// control directories and the output directory.
fn walk_tree(root: &Path, output: &Path) -> Result<Vec<PathBuf>, TranslateError> {
    let output = lexical_absolute(output);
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
            if lexical_absolute(&full) == output {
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

/// Whether `program`'s emitted items reference the type `target`.
fn unit_uses_type(program: &Program, target: TypeId) -> bool {
    for function in &program.functions {
        if function.parameters.iter().any(|parameter| {
            value_type_uses(program, target, parameter.value_type, &mut HashSet::new())
        }) {
            return true;
        }
        if value_type_uses(program, target, function.return_type, &mut HashSet::new()) {
            return true;
        }
    }
    for global in &program.globals {
        if value_type_uses(program, target, global.value_type, &mut HashSet::new()) {
            return true;
        }
    }
    for (index, definition) in program.types.iter().enumerate() {
        if TypeId(index as u32) == target {
            continue;
        }
        if type_definition_uses(program, target, definition, &mut HashSet::new()) {
            return true;
        }
    }
    let mut copy = program.clone();
    let mut found = false;
    crate::program_linker::walk_program_expressions(&mut copy, &mut |expression| {
        if !found && expression_uses_type(expression, program, target) {
            found = true;
        }
    });
    crate::program_linker::walk_program_statements(&mut copy, &mut |statement| {
        if !found
            && let Statement::Let {
                value_type: Some(value_type),
                ..
            } = statement
            && value_type_uses(program, target, *value_type, &mut HashSet::new())
        {
            found = true;
        }
    });
    found
}

pub(crate) fn value_type_uses(
    program: &Program,
    target: TypeId,
    ty: ValueType,
    seen: &mut HashSet<TypeId>,
) -> bool {
    let id = match ty {
        ValueType::Aggregate(id) | ValueType::Reference(id) => id,
        _ => return false,
    };
    if id == target {
        return true;
    }
    if !seen.insert(id) {
        return false;
    }
    program
        .definition(id)
        .is_some_and(|definition| type_definition_uses(program, target, definition, seen))
}

pub(crate) fn type_definition_uses(
    program: &Program,
    target: TypeId,
    definition: &TypeDefinition,
    seen: &mut HashSet<TypeId>,
) -> bool {
    match definition {
        TypeDefinition::Record { fields, .. } | TypeDefinition::Object { fields, .. } => fields
            .iter()
            .any(|field| value_type_uses(program, target, field.value_type, seen)),
        TypeDefinition::Array { element, .. }
        | TypeDefinition::List { element }
        | TypeDefinition::Run { element, .. }
        | TypeDefinition::Set { element, .. }
        | TypeDefinition::Channel { element, .. } => {
            value_type_uses(program, target, *element, seen)
        }
        TypeDefinition::Access { target: value, .. } => {
            value_type_uses(program, target, *value, seen)
        }
        TypeDefinition::Interface { methods, .. } => methods.iter().any(|method| {
            method
                .parameters
                .iter()
                .any(|parameter| value_type_uses(program, target, parameter.value_type, seen))
                || value_type_uses(program, target, method.return_type, seen)
        }),
        TypeDefinition::Enum {
            variants,
            discriminant,
            ..
        } => {
            if let Some(ty) = discriminant
                && value_type_uses(program, target, *ty, seen)
            {
                return true;
            }
            variants.iter().any(|variant| {
                variant
                    .fields
                    .iter()
                    .any(|field| value_type_uses(program, target, field.value_type, seen))
            })
        }
        TypeDefinition::Optional { value } => value_type_uses(program, target, *value, seen),
        TypeDefinition::Tuple { elements } => elements
            .iter()
            .any(|element| value_type_uses(program, target, *element, seen)),
        TypeDefinition::Mapping { key, value, .. } => {
            value_type_uses(program, target, *key, seen)
                || value_type_uses(program, target, *value, seen)
        }
        TypeDefinition::Function {
            parameters,
            return_type,
            ..
        } => {
            parameters
                .iter()
                .any(|parameter| value_type_uses(program, target, *parameter, seen))
                || value_type_uses(program, target, *return_type, seen)
        }
        TypeDefinition::Cell { inner, .. } => value_type_uses(program, target, *inner, seen),
        TypeDefinition::Future { output } => value_type_uses(program, target, *output, seen),
        TypeDefinition::Generator { yielded, returned } => {
            value_type_uses(program, target, *yielded, seen)
                || value_type_uses(program, target, *returned, seen)
        }
        TypeDefinition::ThreadHandle { result } => value_type_uses(program, target, *result, seen),
        TypeDefinition::GenericInstance { base, arguments } => {
            *base == target
                || arguments
                    .iter()
                    .any(|argument| value_type_uses(program, target, *argument, seen))
        }
    }
}

pub(crate) fn expression_uses_type(
    expression: &Expression,
    program: &Program,
    target: TypeId,
) -> bool {
    let mut types: Vec<ValueType> = vec![];
    match &expression.kind {
        ExpressionKind::Convert { to, .. } => types.push(*to),
        ExpressionKind::Load { value_type, .. }
        | ExpressionKind::VolatileLoad { value_type, .. }
        | ExpressionKind::Record { value_type, .. }
        | ExpressionKind::Array { value_type, .. }
        | ExpressionKind::Variant { value_type, .. }
        | ExpressionKind::Some { value_type, .. }
        | ExpressionKind::None { value_type }
        | ExpressionKind::Closure { value_type, .. }
        | ExpressionKind::Share { value_type, .. }
        | ExpressionKind::Downgrade { value_type, .. }
        | ExpressionKind::Upgrade { value_type, .. }
        | ExpressionKind::CellNew { value_type, .. }
        | ExpressionKind::Atomic { value_type, .. }
        | ExpressionKind::ChannelNew { value_type }
        | ExpressionKind::TypedTuple { value_type, .. }
        | ExpressionKind::TypedMap { value_type, .. }
        | ExpressionKind::SetLiteral { value_type, .. }
        | ExpressionKind::ContainerLen { value_type, .. }
        | ExpressionKind::Length { value_type, .. }
        | ExpressionKind::Text { value_type, .. }
        | ExpressionKind::Measure { value_type, .. }
        | ExpressionKind::Count { value_type, .. }
        | ExpressionKind::Duplicate { value_type, .. }
        | ExpressionKind::Borrow { value_type, .. }
        | ExpressionKind::Own { value_type, .. }
        | ExpressionKind::Repeat { value_type, .. }
        | ExpressionKind::New { value_type, .. }
        | ExpressionKind::Sequence { value_type, .. }
        | ExpressionKind::Zero(value_type) => types.push(*value_type),
        ExpressionKind::IsInstance { target: value, .. } => types.push(*value),
        ExpressionKind::Downcast {
            target: value,
            result_type,
            ..
        } => {
            types.push(*value);
            types.push(*result_type);
        }
        ExpressionKind::CallAddress { return_type, .. } => types.push(*return_type),
        ExpressionKind::Spawn { result_type, .. }
        | ExpressionKind::Receive { result_type, .. }
        | ExpressionKind::MapGet { result_type, .. } => types.push(*result_type),
        ExpressionKind::CheckedBinary { result_type, .. }
        | ExpressionKind::CheckedUnary { result_type, .. } => {
            if let Some(ty) = result_type {
                types.push(*ty);
            }
        }
        _ => {}
    }
    types
        .into_iter()
        .any(|ty| value_type_uses(program, target, ty, &mut HashSet::new()))
}

/// Combines the lowered units into one semantic program, its exported
/// functions and its entry point.
///
/// Each unit's `TypeId`s are remapped into the merged type table and its
/// `ModuleId`s are shifted so that ids from different files cannot collide.
/// File-local globals are given unit-qualified names so that equal-looking
/// definitions stay distinct variables, and file-local functions whose names
/// another unit also defines are likewise made distinct. Functions and
/// declarations are reconciled by name, and conflicting claims or target
/// layouts are reported rather than silently overwritten.
#[cfg(test)]
fn merge_units(
    units: &[LoweredUnit],
) -> Result<(Program, HashSet<String>, Option<String>), TranslateError> {
    let dependencies: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); units.len()];
    let (program, exported, entry, _) = merge_units_tracked(units, &dependencies)?;
    Ok((program, exported, entry))
}

/// [`merge_units`] that also reports which unit each merged item came from, so
/// the workspace linker can split the linked program back into member crates.
///
/// `unit_dependencies` is, for each unit, the set of units whose crates its
/// crate transitively depends on. When two units define the same named type,
/// ownership moves to an upstream unit its current owner depends on, and from
/// an unrelated first declarer to the upstream provider of a chain that uses
/// the type, so that the owner is always a crate every consumer can import
/// through Cargo.
pub(crate) fn merge_units_tracked(
    units: &[LoweredUnit],
    unit_dependencies: &[BTreeSet<usize>],
) -> Result<(Program, HashSet<String>, Option<String>, UnitOwnership), TranslateError> {
    let mut program = Program::default();
    let mut exported = HashSet::new();
    let mut entry = None;
    let mut ownership = UnitOwnership {
        entries: vec![None; units.len()],
        ..UnitOwnership::default()
    };
    let type_providers = type_providers(units, unit_dependencies);
    let mut type_names: HashMap<String, (TypeId, usize, PathBuf)> = HashMap::new();
    let mut taken_names: HashSet<String> = units
        .iter()
        .flat_map(|unit| unit.program.bound_names())
        .collect();
    let mut function_owners: HashMap<String, HashSet<usize>> = HashMap::new();
    for (unit_index, unit) in units.iter().enumerate() {
        for function in &unit.program.functions {
            function_owners
                .entry(function.name.clone())
                .or_default()
                .insert(unit_index);
        }
    }
    let mut global_owners: HashMap<String, HashSet<usize>> = HashMap::new();
    for (unit_index, unit) in units.iter().enumerate() {
        for global in &unit.program.globals {
            global_owners
                .entry(global.name.clone())
                .or_default()
                .insert(unit_index);
        }
    }

    // Name the file-local globals and functions of every unit before
    // merging, in the order the merge applies the renames, so a cross-unit
    // declaration can take the final name of the function it matches.
    let mut unit_global_renames: Vec<Vec<(String, String)>> = Vec::with_capacity(units.len());
    let mut unit_function_renames: Vec<Vec<(String, String)>> = Vec::with_capacity(units.len());
    for (unit_index, unit) in units.iter().enumerate() {
        let global_renames = unit
            .program
            .globals
            .iter()
            .filter(|global| {
                unit.program
                    .global_meta
                    .get(&global.name)
                    .map_or_else(Linkage::default, |meta| meta.linkage)
                    == Linkage::Internal
            })
            .map(|global| {
                (
                    global.name.clone(),
                    qualified_unit_name(&global.name, unit_index, &mut taken_names),
                )
            })
            .collect();
        let function_renames = unit
            .program
            .functions
            .iter()
            .filter(|function| {
                let Some(owners) = function_owners.get(&function.name) else {
                    return false;
                };
                if owners.len() <= 1 {
                    return false;
                }
                let meta = unit.program.function_meta.get(&function.name);
                let linkage = meta.map_or_else(Linkage::default, |meta| meta.linkage);
                if linkage == Linkage::Internal {
                    return true;
                }
                // A C++ function with external linkage may share its lowered
                // name with another unit's function (an overload, or a C
                // function of the same name): give each a unit-qualified name,
                // except a C symbol, whose name every unit's declarations
                // match.
                let Some(key) = meta.and_then(|meta| meta.linkage_key.as_deref()) else {
                    return false;
                };
                if key.starts_with("c ") {
                    return false;
                }
                owners.iter().any(|&other| {
                    other != unit_index && unit_has_external_function(&units[other], &function.name)
                })
            })
            .map(|function| {
                (
                    function.name.clone(),
                    qualified_unit_name(&function.name, unit_index, &mut taken_names),
                )
            })
            .collect();
        unit_global_renames.push(global_renames);
        unit_function_renames.push(function_renames);
    }
    let declaration_renames =
        linkage_declaration_renames(units, &unit_function_renames, &mut taken_names);

    for (unit_index, unit) in units.iter().enumerate() {
        let start_types = program.types.len();
        let mut type_map: Vec<u32> = Vec::with_capacity(unit.program.types.len());
        let mut new_type_count = 0usize;

        for (type_index, definition) in unit.program.types.iter().enumerate() {
            let id = u32::try_from(start_types + new_type_count)
                .map_err(|_| TranslateError::new("too many lowered types to merge"))?;
            if let Some(name) = type_definition_name(definition) {
                if let Some((existing, owner_unit, owner_path)) = type_names.get(name).cloned() {
                    if owner_path == unit.path {
                        return Err(TranslateError::new(format!(
                            "type name {name:?} is defined twice in {}",
                            unit.path.display()
                        )));
                    }
                    type_map.push(existing.0);
                    let candidate_uses_type =
                        unit_uses_type(&unit.program, TypeId(type_index as u32));
                    let owner_depends_on_candidate = unit_dependencies
                        .get(owner_unit)
                        .is_some_and(|dependencies| dependencies.contains(&unit_index));
                    let owner_unrelated = !owner_depends_on_candidate
                        && !unit_dependencies
                            .get(unit_index)
                            .is_some_and(|dependencies| dependencies.contains(&owner_unit));
                    let candidate_is_provider = type_providers
                        .get(name)
                        .is_some_and(|providers| providers.contains(&unit_index));
                    // Ownership moves to an upstream candidate the current
                    // owner's crate depends on, or from an unrelated first
                    // declarer to the upstream provider of a crate chain that
                    // uses the type.
                    if candidate_uses_type
                        && (owner_depends_on_candidate
                            || (owner_unrelated && candidate_is_provider))
                    {
                        if let Some(slot) = ownership.types.get_mut(existing.0 as usize) {
                            *slot = Some(unit_index);
                        }
                        type_names
                            .insert(name.to_string(), (existing, unit_index, unit.path.clone()));
                    }
                    continue;
                }
                type_names.insert(
                    name.to_string(),
                    (TypeId(id), unit_index, unit.path.clone()),
                );
            }
            type_map.push(id);
            new_type_count += 1;
        }

        let module_offset = u32::try_from(program.modules.len())
            .map_err(|_| TranslateError::new("too many modules to merge"))?;
        let mut remapped = unit.program.clone();
        let mut protected: HashSet<String> = unit.exported.clone();
        if entry.is_none()
            && let Some(entry_name) = &unit.entry
        {
            protected.insert(entry_name.clone());
        }
        for (name, qualified) in &unit_global_renames[unit_index] {
            if !remapped.rename_global_protecting(name, qualified, &protected)
                && global_owners
                    .get(name)
                    .is_some_and(|owners| owners.iter().any(|owner| *owner != unit_index))
            {
                return Err(TranslateError::new(format!(
                    "cannot isolate file-local global {name:?} in {}: a closure capture shadows it \
                     and cannot be lifted, so units defining it would share or conflict by name; \
                     rename the capture or make the global external",
                    unit.path.display()
                )));
            }
        }
        let renamed_functions: HashMap<String, String> =
            unit_function_renames[unit_index].iter().cloned().collect();
        for (name, qualified) in &unit_function_renames[unit_index] {
            rename_unit_function(&mut remapped, name, qualified);
        }
        rename_linkage_declarations(
            &mut remapped,
            &declaration_renames[unit_index],
            &mut taken_names,
        );
        remap_program(&mut remapped, &type_map, module_offset)?;

        for (index, mapped) in type_map.iter().enumerate() {
            let mapped = *mapped as usize;
            if mapped >= start_types {
                if program.types.len() != mapped {
                    return Err(TranslateError::new(format!(
                        "internal error: merged type index {mapped} does not match {}",
                        program.types.len()
                    )));
                }
                program.types.push(remapped.types[index].clone());
                ownership.types.push(Some(unit_index));
            } else if program.types.get(mapped) != Some(&remapped.types[index]) {
                let name = type_definition_name(&remapped.types[index])
                    .unwrap_or("<anonymous>")
                    .to_string();
                return Err(TranslateError::new(format!(
                    "conflicting definitions of type {name:?} in {}",
                    unit.path.display()
                )));
            }
        }

        program.modules.extend(remapped.modules);
        let body_count = remapped.body.len();
        program.body.extend(remapped.body);
        ownership.body.extend(vec![unit_index; body_count]);
        let incoming_function_meta = remapped.function_meta;
        let incoming_declaration_meta = remapped.declaration_meta;

        let mut function_names: HashSet<String> = program
            .functions
            .iter()
            .map(|function| function.name.clone())
            .collect();
        for function in remapped.functions {
            if let Some(existing) = program
                .functions
                .iter()
                .find(|existing| existing.name == function.name)
            {
                let existing_linkage = program
                    .function_meta
                    .get(&function.name)
                    .map_or_else(Linkage::default, |meta| meta.linkage);
                let incoming_linkage = incoming_function_meta
                    .get(&function.name)
                    .map_or_else(Linkage::default, |meta| meta.linkage);
                let deduplicated = existing == &function
                    && matches!(existing_linkage, Linkage::Weak | Linkage::LinkOnce)
                    && matches!(incoming_linkage, Linkage::Weak | Linkage::LinkOnce);
                if !deduplicated {
                    return Err(TranslateError::new(format!(
                        "multiple conflicting definitions of function {:?}",
                        function.name
                    )));
                }
                ownership
                    .functions
                    .entry(function.name.clone())
                    .or_insert(unit_index);
                continue;
            }
            let name = function.name.clone();
            let mismatch = program
                .declarations
                .iter()
                .filter(|declaration| declaration.name == name)
                .find_map(|declaration| {
                    declaration_matches_function(
                        declaration,
                        program.declaration_meta.get(&name),
                        &function,
                        incoming_function_meta.get(&name),
                    )
                    .err()
                });
            if let Some(reason) = mismatch {
                return Err(TranslateError::new(format!(
                    "declaration and definition of function {name:?} are incompatible: {reason}"
                )));
            }
            if program
                .declarations
                .iter()
                .any(|declaration| declaration.name == name)
            {
                program
                    .declarations
                    .retain(|declaration| declaration.name != name);
                program.declaration_meta.remove(&name);
            }
            ownership
                .functions
                .insert(function.name.clone(), unit_index);
            function_names.insert(name);
            program.functions.push(function);
        }

        let incoming_globals: HashSet<String> = remapped
            .globals
            .iter()
            .map(|global| global.name.clone())
            .collect();
        for declaration in remapped.declarations {
            let name = declaration.name.clone();
            if declaration.kind == DeclarationKind::MutableGlobal
                && (incoming_globals.contains(&name)
                    || program.globals.iter().any(|global| global.name == name))
            {
                // A global's definition (here or in another unit) is what
                // this unit's reference names.
                continue;
            }
            if function_names.contains(&name) {
                let Some(function) = program
                    .functions
                    .iter()
                    .find(|function| function.name == name)
                else {
                    continue;
                };
                let function_meta = incoming_function_meta
                    .get(&name)
                    .or_else(|| program.function_meta.get(&name));
                if let Err(reason) = declaration_matches_function(
                    &declaration,
                    incoming_declaration_meta.get(&name),
                    function,
                    function_meta,
                ) {
                    return Err(TranslateError::new(format!(
                        "declaration and definition of function {name:?} are incompatible: {reason}"
                    )));
                }
                continue;
            }
            if let Some(existing) = program
                .declarations
                .iter()
                .find(|existing| existing.name == declaration.name)
            {
                if !same_declaration(existing, &declaration) {
                    return Err(TranslateError::new(format!(
                        "conflicting declarations of {:?}",
                        declaration.name
                    )));
                }
                if let Err(reason) = declaration_meta_matches(
                    program.declaration_meta.get(&name),
                    incoming_declaration_meta.get(&name),
                ) {
                    return Err(TranslateError::new(format!(
                        "declarations of {name:?} are incompatible: {reason}"
                    )));
                }
                continue;
            }
            program.declarations.push(declaration);
        }

        for global in remapped.globals {
            if program.declarations.iter().any(|declaration| {
                declaration.name == global.name
                    && declaration.kind == DeclarationKind::MutableGlobal
            }) {
                program.declarations.retain(|declaration| {
                    !(declaration.name == global.name
                        && declaration.kind == DeclarationKind::MutableGlobal)
                });
                program.declaration_meta.remove(&global.name);
            }
            if let Some(existing) = program
                .globals
                .iter()
                .find(|existing| existing.name == global.name)
            {
                if existing != &global {
                    return Err(TranslateError::new(format!(
                        "conflicting definitions of global {:?}",
                        global.name
                    )));
                }
                ownership
                    .globals
                    .entry(global.name.clone())
                    .or_insert(unit_index);
                continue;
            }
            ownership.globals.insert(global.name.clone(), unit_index);
            program.globals.push(global);
        }

        for member in remapped.members {
            if program.members.contains(&member) {
                continue;
            }
            if program
                .members
                .iter()
                .any(|existing| existing.of == member.of && existing.name == member.name)
            {
                return Err(TranslateError::new(format!(
                    "conflicting members named {:?} on type {}",
                    member.name, member.of.0
                )));
            }
            program.members.push(member);
        }

        for implementation in remapped.implementations {
            if program.implementations.contains(&implementation) {
                continue;
            }
            if program.implementations.iter().any(|existing| {
                existing.interface == implementation.interface && existing.of == implementation.of
            }) {
                return Err(TranslateError::new(format!(
                    "conflicting implementations of interface {} for type {}",
                    implementation.interface.0, implementation.of.0
                )));
            }
            program.implementations.push(implementation);
        }

        program.claims.exported.extend(remapped.claims.exported);
        program.claims.constants.extend(remapped.claims.constants);
        program.claims.referring.extend(remapped.claims.referring);
        merge_map(
            &mut program.claims.targets,
            remapped.claims.targets,
            "claims.targets",
        )?;
        merge_map(
            &mut program.claims.locals,
            remapped.claims.locals,
            "claims.locals",
        )?;
        merge_map(
            &mut program.claims.fields,
            remapped.claims.fields,
            "claims.fields",
        )?;
        merge_map(
            &mut program.claims.roles,
            remapped.claims.roles,
            "claims.roles",
        )?;
        merge_map(
            &mut program.claims.dispatchers,
            remapped.claims.dispatchers,
            "claims.dispatchers",
        )?;
        merge_map(
            &mut program.claims.tagged,
            remapped.claims.tagged,
            "claims.tagged",
        )?;
        merge_text_encodings(&mut program.claims.text, remapped.claims.text)?;

        merge_target_layout(&mut program.target_layout, remapped.target_layout)?;
        merge_map(
            &mut program.function_meta,
            incoming_function_meta,
            "function metadata",
        )?;
        merge_map(&mut program.type_meta, remapped.type_meta, "type metadata")?;
        merge_map(
            &mut program.global_meta,
            remapped.global_meta,
            "global metadata",
        )?;
        let mut declaration_meta = incoming_declaration_meta;
        let global_names: HashSet<String> = program
            .globals
            .iter()
            .map(|global| global.name.clone())
            .collect();
        declaration_meta
            .retain(|name, _| !function_names.contains(name) && !global_names.contains(name));
        merge_map(
            &mut program.declaration_meta,
            declaration_meta,
            "declaration metadata",
        )?;

        exported.extend(unit.exported.iter().map(|name| {
            renamed_functions
                .get(name)
                .cloned()
                .unwrap_or_else(|| name.clone())
        }));
        if entry.is_none() {
            entry = unit.entry.as_ref().map(|name| {
                renamed_functions
                    .get(name)
                    .cloned()
                    .unwrap_or_else(|| name.clone())
            });
        }
        ownership.entries[unit_index] = unit.entry.as_ref().map(|name| {
            renamed_functions
                .get(name)
                .cloned()
                .unwrap_or_else(|| name.clone())
        });
    }
    // A declaration still without a translated definition can only be
    // called through the C ABI, whose symbol is the function's own name.
    // C++-linkage functions have mangled symbols a C declaration cannot
    // name, so their calls are refused rather than silently emitted as
    // `extern "C"`. An external mutable global has no verified Rust
    // form either: it is refused rather than emitted as a library constant.
    for declaration in &program.declarations {
        if declaration.kind == DeclarationKind::MutableGlobal {
            return Err(TranslateError::new(format!(
                "`{}` is an external mutable global that no translated unit defines; \
                 it cannot be emitted without the library that provides it",
                declaration.name
            )));
        }
        if !declaration.kind.is_function() {
            continue;
        }
        let convention = program
            .declaration_meta
            .get(&declaration.name)
            .map_or_else(CallingConvention::default, |meta| meta.calling_convention);
        if convention == CallingConvention::Cxx {
            return Err(TranslateError::new(format!(
                "`{}` is declared with C++ linkage but is defined in no translated unit; \
                 a C++ symbol is mangled and cannot be called through the C ABI",
                declaration.name
            )));
        }
    }
    Ok((program, exported, entry, ownership))
}

/// For each named type, the units that define and use it and that some other
/// unit defining and using the same type depends on: the upstream providers
/// of cross-crate uses of the type.
fn type_providers(
    units: &[LoweredUnit],
    unit_dependencies: &[BTreeSet<usize>],
) -> HashMap<String, HashSet<usize>> {
    let mut defining: HashMap<String, Vec<usize>> = HashMap::new();
    for (unit_index, unit) in units.iter().enumerate() {
        for (type_index, definition) in unit.program.types.iter().enumerate() {
            if !unit_uses_type(&unit.program, TypeId(type_index as u32)) {
                continue;
            }
            if let Some(name) = type_definition_name(definition) {
                let definers = defining.entry(name.to_string()).or_default();
                if !definers.contains(&unit_index) {
                    definers.push(unit_index);
                }
            }
        }
    }
    let mut providers: HashMap<String, HashSet<usize>> = HashMap::new();
    for (name, definers) in defining {
        for &candidate in &definers {
            let upstream = definers.iter().any(|&other| {
                other != candidate
                    && unit_dependencies
                        .get(other)
                        .is_some_and(|dependencies| dependencies.contains(&candidate))
            });
            if upstream {
                providers.entry(name.clone()).or_default().insert(candidate);
            }
        }
    }
    providers
}

/// Whether `unit` defines a function named `name` with external linkage.
fn unit_has_external_function(unit: &LoweredUnit, name: &str) -> bool {
    unit.program.functions.iter().any(|function| {
        function.name == name
            && unit
                .program
                .function_meta
                .get(&function.name)
                .map_or_else(Linkage::default, |meta| meta.linkage)
                != Linkage::Internal
    })
}

/// A name for the file-local item `base` of the unit at `unit` that no binding
/// in any merged unit uses.
fn qualified_unit_name(base: &str, unit: usize, taken: &mut HashSet<String>) -> String {
    let mut candidate = format!("{base}__{unit}");
    let mut suffix = 0usize;
    while !taken.insert(candidate.clone()) {
        suffix += 1;
        candidate = format!("{base}__{unit}_{suffix}");
    }
    candidate
}

/// Each unit's declarations that name an external function another unit
/// defines, renamed to the name that unit gives the definition: the
/// declaration and definition match by spelling and signature
/// (`linkage_key`), not by the fresh name each unit chose.
fn linkage_declaration_renames(
    units: &[LoweredUnit],
    unit_function_renames: &[Vec<(String, String)>],
    taken: &mut HashSet<String>,
) -> Vec<Vec<(String, String)>> {
    let final_name = |unit: usize, name: &str| -> String {
        unit_function_renames[unit]
            .iter()
            .find(|(from, _)| from == name)
            .map(|(_, to)| to.clone())
            .unwrap_or_else(|| name.to_string())
    };
    let mut functions_by_key: HashMap<String, String> = HashMap::new();
    for (unit_index, unit) in units.iter().enumerate() {
        for function in &unit.program.functions {
            if let Some(key) = unit
                .program
                .function_meta
                .get(&function.name)
                .and_then(|meta| meta.linkage_key.as_ref())
            {
                functions_by_key
                    .entry(key.clone())
                    .or_insert_with(|| final_name(unit_index, &function.name));
            }
        }
    }
    let mut canonical: HashMap<String, String> = HashMap::new();
    let mut reserved: HashSet<String> = functions_by_key.values().cloned().collect();
    let mut renames = vec![Vec::new(); units.len()];
    for (unit_index, unit) in units.iter().enumerate() {
        for declaration in &unit.program.declarations {
            let Some(key) = unit
                .program
                .declaration_meta
                .get(&declaration.name)
                .and_then(|meta| meta.linkage_key.as_ref())
            else {
                continue;
            };
            let target = if let Some(name) = functions_by_key.get(key) {
                name.clone()
            } else if let Some(name) = canonical.get(key) {
                name.clone()
            } else {
                let mut candidate = declaration.name.clone();
                if reserved.contains(&candidate)
                    || canonical.values().any(|name| name == &candidate)
                {
                    let base = declaration.name.clone();
                    let mut suffix = 1usize;
                    loop {
                        suffix += 1;
                        candidate = format!("{base}_{suffix}");
                        if !reserved.contains(&candidate)
                            && !canonical.values().any(|name| name == &candidate)
                            && !taken.contains(&candidate)
                        {
                            break;
                        }
                    }
                }
                reserved.insert(candidate.clone());
                taken.insert(candidate.clone());
                canonical.insert(key.clone(), candidate.clone());
                candidate
            };
            if target != declaration.name {
                renames[unit_index].push((declaration.name.clone(), target));
            }
        }
    }
    renames
}

/// Gives each declaration the name of the function it matched and moves
/// every reference to it in `program`, through temporary names so two
/// swapped declarations do not collide.
fn rename_linkage_declarations(
    program: &mut Program,
    renames: &[(String, String)],
    taken: &mut HashSet<String>,
) {
    if renames.is_empty() {
        return;
    }
    let mut temps = Vec::with_capacity(renames.len());
    for (from, _) in renames {
        let mut candidate = format!("__uast_linkage_{from}");
        let mut suffix = 1usize;
        while !taken.insert(candidate.clone()) {
            suffix += 1;
            candidate = format!("__uast_linkage_{from}_{suffix}");
        }
        temps.push(candidate);
    }
    for ((from, _), temp) in renames.iter().zip(&temps) {
        rename_unit_function(program, from, temp);
    }
    for ((_, to), temp) in renames.iter().zip(&temps) {
        rename_unit_function(program, temp, to);
    }
}

/// Gives the file-local function `from` the name `to`, moving every
/// intra-unit reference to it, its metadata, and any declaration beside it.
fn rename_unit_function(program: &mut Program, from: &str, to: &str) {
    program.rename_function(from, to);
    rename_closure_references(program, from, to);
    if let Some(meta) = program.function_meta.remove(from) {
        program.function_meta.insert(to.to_string(), meta);
    }
    if let Some(role) = program.claims.roles.remove(from) {
        program.claims.roles.insert(to.to_string(), role);
    }
    if program.claims.referring.remove(from) {
        program.claims.referring.insert(to.to_string());
    }
    for declaration in &mut program.declarations {
        if declaration.name == from {
            declaration.name = to.to_string();
        }
    }
    if let Some(meta) = program.declaration_meta.remove(from) {
        program.declaration_meta.insert(to.to_string(), meta);
    }
}

/// [`Program::rename_function`] leaves closure targets alone; name them `to`
/// where they name `from`.
fn rename_closure_references(program: &mut Program, from: &str, to: &str) {
    for function in &mut program.functions {
        for parameter in &mut function.parameters {
            if let Some(default) = &mut parameter.default {
                rename_closure_in_expression(default, from, to);
            }
        }
        rename_closure_in_statements(&mut function.body, from, to);
    }
    for global in &mut program.globals {
        rename_closure_in_expression(&mut global.value, from, to);
    }
    rename_closure_in_statements(&mut program.body, from, to);
    for definition in &mut program.types {
        if let TypeDefinition::Interface { methods, .. } = definition {
            for method in methods {
                for parameter in &mut method.parameters {
                    if let Some(default) = &mut parameter.default {
                        rename_closure_in_expression(default, from, to);
                    }
                }
            }
        }
    }
}

fn rename_closure_in_statements(statements: &mut [Statement], from: &str, to: &str) {
    for statement in statements {
        rename_closure_in_statement(statement, from, to);
    }
}

fn rename_closure_in_statement(statement: &mut Statement, from: &str, to: &str) {
    match statement {
        Statement::Let { value, .. } | Statement::Assign { value, .. } => {
            rename_closure_in_expression(value, from, to);
        }
        Statement::Set { place, value, .. } => {
            rename_closure_in_place(place, from, to);
            rename_closure_in_expression(value, from, to);
        }
        Statement::Push { list, value } => {
            rename_closure_in_expression(list, from, to);
            rename_closure_in_expression(value, from, to);
        }
        Statement::If {
            condition,
            then_body,
            else_body,
        } => {
            rename_closure_in_expression(condition, from, to);
            rename_closure_in_statements(then_body, from, to);
            rename_closure_in_statements(else_body, from, to);
        }
        Statement::While {
            condition, body, ..
        } => {
            rename_closure_in_expression(condition, from, to);
            rename_closure_in_statements(body, from, to);
        }
        Statement::Return { value }
        | Statement::Assert { condition: value }
        | Statement::Evaluate { value }
        | Statement::TypedRaise { value } => rename_closure_in_expression(value, from, to),
        Statement::Print { values } => rename_closure_in_expressions(values, from, to),
        Statement::Store { address, value, .. }
        | Statement::VolatileStore { address, value, .. } => {
            rename_closure_in_expression(address, from, to);
            rename_closure_in_expression(value, from, to);
        }
        Statement::Break { .. }
        | Statement::Continue { .. }
        | Statement::Goto { .. }
        | Statement::Label { .. }
        | Statement::Unbind { .. }
        | Statement::Fence { .. } => {}
        Statement::ForEach { iterable, body, .. } => {
            rename_closure_in_expression(iterable, from, to);
            rename_closure_in_statements(body, from, to);
        }
        Statement::Try {
            body,
            handlers,
            else_body,
            finally_body,
        } => {
            rename_closure_in_statements(body, from, to);
            for handler in handlers {
                if let Some(matches) = &mut handler.matches {
                    rename_closure_in_expression(matches, from, to);
                }
                rename_closure_in_statements(&mut handler.body, from, to);
            }
            rename_closure_in_statements(else_body, from, to);
            rename_closure_in_statements(finally_body, from, to);
        }
        Statement::Raise { value } => {
            if let Some(value) = value {
                rename_closure_in_expression(value, from, to);
            }
        }
        Statement::Remove { container, key } | Statement::ContainerRemove { container, key } => {
            rename_closure_in_expression(container, from, to);
            rename_closure_in_expression(key, from, to);
        }
        Statement::Spread { from: source, .. } => rename_closure_in_expression(source, from, to),
        Statement::Match { scrutinee, arms } => {
            rename_closure_in_expression(scrutinee, from, to);
            for arm in arms {
                if let Some(guard) = &mut arm.guard {
                    rename_closure_in_expression(guard, from, to);
                }
                rename_closure_in_statements(&mut arm.body, from, to);
            }
        }
        Statement::Defer { body } => rename_closure_in_statements(body, from, to),
        Statement::TypedTry {
            body,
            handlers,
            finally_body,
        } => {
            rename_closure_in_statements(body, from, to);
            for handler in handlers {
                rename_closure_in_statements(&mut handler.body, from, to);
            }
            rename_closure_in_statements(finally_body, from, to);
        }
        Statement::MapInsert { map, key, value } => {
            rename_closure_in_expression(map, from, to);
            rename_closure_in_expression(key, from, to);
            rename_closure_in_expression(value, from, to);
        }
        Statement::SetInsert { set, value } => {
            rename_closure_in_expression(set, from, to);
            rename_closure_in_expression(value, from, to);
        }
        Statement::Select { arms, default_body } => {
            for arm in arms {
                rename_closure_in_expression(&mut arm.channel, from, to);
                if let Some(send_value) = &mut arm.send_value {
                    rename_closure_in_expression(send_value, from, to);
                }
                rename_closure_in_statements(&mut arm.body, from, to);
            }
            if let Some(default_body) = default_body {
                rename_closure_in_statements(default_body, from, to);
            }
        }
    }
}

fn rename_closure_in_place(place: &mut Place, from: &str, to: &str) {
    for projection in &mut place.path {
        if let Projection::Index(index) = projection {
            rename_closure_in_expression(index, from, to);
        }
    }
}

fn rename_closure_in_expressions(expressions: &mut [Expression], from: &str, to: &str) {
    for expression in expressions {
        rename_closure_in_expression(expression, from, to);
    }
}

fn rename_closure_in_expression(expression: &mut Expression, from: &str, to: &str) {
    match &mut expression.kind {
        ExpressionKind::Literal(_)
        | ExpressionKind::Name(_)
        | ExpressionKind::Zero(_)
        | ExpressionKind::Function { .. }
        | ExpressionKind::Import { .. }
        | ExpressionKind::Bound { .. }
        | ExpressionKind::FunctionAddress { .. }
        | ExpressionKind::Text { .. }
        | ExpressionKind::None { .. }
        | ExpressionKind::ChannelNew { .. } => {}
        ExpressionKind::Closure { function, .. } => {
            if function == from {
                *function = to.to_string();
            }
        }
        ExpressionKind::Binary { left, right, .. } => {
            rename_closure_in_expression(left, from, to);
            rename_closure_in_expression(right, from, to);
        }
        ExpressionKind::Unary { operand, .. } => rename_closure_in_expression(operand, from, to),
        ExpressionKind::Call { arguments, .. } => {
            rename_closure_in_expressions(arguments, from, to);
        }
        ExpressionKind::Convert { value, .. } => rename_closure_in_expression(value, from, to),
        ExpressionKind::Load { address, .. } => rename_closure_in_expression(address, from, to),
        ExpressionKind::Field { value, .. } => rename_closure_in_expression(value, from, to),
        ExpressionKind::Index { value, index } => {
            rename_closure_in_expression(value, from, to);
            rename_closure_in_expression(index, from, to);
        }
        ExpressionKind::Record { fields, .. } | ExpressionKind::Variant { fields, .. } => {
            for (_, field) in fields {
                rename_closure_in_expression(field, from, to);
            }
        }
        ExpressionKind::Array { elements, .. } => {
            for (_, element) in elements {
                rename_closure_in_expression(element, from, to);
            }
        }
        ExpressionKind::Address(place)
        | ExpressionKind::Measure { place, .. }
        | ExpressionKind::Count { place, .. }
        | ExpressionKind::Duplicate { place, .. }
        | ExpressionKind::Move { place }
        | ExpressionKind::Borrow { place, .. } => rename_closure_in_place(place, from, to),
        ExpressionKind::New { fields, .. } => {
            for (_, field) in fields {
                rename_closure_in_expression(field, from, to);
            }
        }
        ExpressionKind::Sequence { elements, .. } => {
            rename_closure_in_expressions(elements, from, to);
        }
        ExpressionKind::Length { value, .. }
        | ExpressionKind::Own { value, .. }
        | ExpressionKind::Share { value, .. }
        | ExpressionKind::Some { value, .. }
        | ExpressionKind::CellNew { value, .. }
        | ExpressionKind::IsInstance { value, .. }
        | ExpressionKind::Await { future: value }
        | ExpressionKind::Yield { value } => rename_closure_in_expression(value, from, to),
        ExpressionKind::Map { entries } => {
            for (key, value) in entries {
                rename_closure_in_expression(key, from, to);
                rename_closure_in_expression(value, from, to);
            }
        }
        ExpressionKind::Tuple { elements } => {
            rename_closure_in_expressions(elements, from, to);
        }
        ExpressionKind::Invoke { callee, arguments } => {
            rename_closure_in_expression(callee, from, to);
            for argument in arguments {
                match argument {
                    Argument::Positional(expression)
                    | Argument::Keyword(_, expression)
                    | Argument::Spread(expression)
                    | Argument::SpreadKeywords(expression) => {
                        rename_closure_in_expression(expression, from, to);
                    }
                }
            }
        }
        ExpressionKind::Conditional {
            condition,
            then_value,
            else_value,
        } => {
            rename_closure_in_expression(condition, from, to);
            rename_closure_in_expression(then_value, from, to);
            rename_closure_in_expression(else_value, from, to);
        }
        ExpressionKind::Slice {
            value,
            start,
            stop,
            step,
        } => {
            rename_closure_in_expression(value, from, to);
            for bound in [start, stop, step].into_iter().flatten() {
                rename_closure_in_expression(bound, from, to);
            }
        }
        ExpressionKind::Namespace { body } => rename_closure_in_statements(body, from, to),
        ExpressionKind::Class { bases, members, .. } => {
            rename_closure_in_expressions(bases, from, to);
            rename_closure_in_expression(members, from, to);
        }
        ExpressionKind::Assign { value, .. } => rename_closure_in_expression(value, from, to),
        ExpressionKind::CallAddress {
            address, arguments, ..
        } => {
            rename_closure_in_expression(address, from, to);
            rename_closure_in_expressions(arguments, from, to);
        }
        ExpressionKind::Target { reference }
        | ExpressionKind::CloneRef { reference }
        | ExpressionKind::Downgrade { reference, .. }
        | ExpressionKind::Upgrade { reference, .. } => {
            rename_closure_in_expression(reference, from, to);
        }
        ExpressionKind::Repeat { value, count, .. } => {
            rename_closure_in_expression(value, from, to);
            rename_closure_in_expression(count, from, to);
        }
        ExpressionKind::Resize {
            place,
            count,
            value,
        } => {
            rename_closure_in_place(place, from, to);
            rename_closure_in_expression(count, from, to);
            rename_closure_in_expression(value, from, to);
        }
        ExpressionKind::CheckedBinary { left, right, .. } => {
            rename_closure_in_expression(left, from, to);
            rename_closure_in_expression(right, from, to);
        }
        ExpressionKind::CheckedUnary { operand, .. } => {
            rename_closure_in_expression(operand, from, to);
        }
        ExpressionKind::CallValue { callee, arguments } => {
            rename_closure_in_expression(callee, from, to);
            rename_closure_in_expressions(arguments, from, to);
        }
        ExpressionKind::CellGet { cell } => rename_closure_in_expression(cell, from, to),
        ExpressionKind::CellSet { cell, value } => {
            rename_closure_in_expression(cell, from, to);
            rename_closure_in_expression(value, from, to);
        }
        ExpressionKind::Downcast { value, .. } => rename_closure_in_expression(value, from, to),
        ExpressionKind::Atomic {
            address,
            value,
            expected,
            ..
        } => {
            rename_closure_in_expression(address, from, to);
            if let Some(value) = value {
                rename_closure_in_expression(value, from, to);
            }
            if let Some(expected) = expected {
                rename_closure_in_expression(expected, from, to);
            }
        }
        ExpressionKind::VolatileLoad { address, .. } => {
            rename_closure_in_expression(address, from, to);
        }
        ExpressionKind::Spawn {
            callee, arguments, ..
        } => {
            rename_closure_in_expression(callee, from, to);
            rename_closure_in_expressions(arguments, from, to);
        }
        ExpressionKind::Join { handle } => rename_closure_in_expression(handle, from, to),
        ExpressionKind::Send { channel, value } => {
            rename_closure_in_expression(channel, from, to);
            rename_closure_in_expression(value, from, to);
        }
        ExpressionKind::Receive { channel, .. } => {
            rename_closure_in_expression(channel, from, to);
        }
        ExpressionKind::TypedTuple { elements, .. }
        | ExpressionKind::SetLiteral { elements, .. } => {
            rename_closure_in_expressions(elements, from, to);
        }
        ExpressionKind::TypedMap { entries, .. } => {
            for (key, value) in entries {
                rename_closure_in_expression(key, from, to);
                rename_closure_in_expression(value, from, to);
            }
        }
        ExpressionKind::MapGet { map, key, .. } => {
            rename_closure_in_expression(map, from, to);
            rename_closure_in_expression(key, from, to);
        }
        ExpressionKind::MapContains { container, key } => {
            rename_closure_in_expression(container, from, to);
            rename_closure_in_expression(key, from, to);
        }
        ExpressionKind::ContainerLen { container, .. } => {
            rename_closure_in_expression(container, from, to);
        }
    }
}

fn type_definition_name(definition: &TypeDefinition) -> Option<&str> {
    match definition {
        TypeDefinition::Record { name, .. }
        | TypeDefinition::Object { name, .. }
        | TypeDefinition::Interface { name, .. }
        | TypeDefinition::Enum { name, .. } => Some(name),
        _ => None,
    }
}

fn same_declaration(a: &Declaration, b: &Declaration) -> bool {
    a.name == b.name
        && a.kind == b.kind
        && a.return_type == b.return_type
        && a.parameters.len() == b.parameters.len()
        && a.parameters.iter().zip(&b.parameters).all(|(left, right)| {
            left.name == right.name
                && left.value_type == right.value_type
                && left.kind == right.kind
        })
}

/// Why `declaration` does not name the function `function`, or `Ok(())` when
/// both agree on what it takes, what it gives, how it is called and how it is
/// linked.
fn declaration_matches_function(
    declaration: &Declaration,
    declaration_meta: Option<&uast_semantic::DeclarationMeta>,
    function: &Function,
    function_meta: Option<&uast_semantic::FunctionMeta>,
) -> Result<(), String> {
    if !declaration.kind.is_function() {
        return Err(format!(
            "the declaration is a {:?}, not a function",
            declaration.kind
        ));
    }
    if declaration.return_type != function.return_type {
        return Err(format!(
            "the return type is {:?} in the declaration and {:?} in the definition",
            declaration.return_type, function.return_type
        ));
    }
    if declaration.parameters.len() != function.parameters.len() {
        return Err(format!(
            "the declaration has {} parameters and the definition has {}",
            declaration.parameters.len(),
            function.parameters.len()
        ));
    }
    for (index, (declared, defined)) in declaration
        .parameters
        .iter()
        .zip(&function.parameters)
        .enumerate()
    {
        if declared.value_type != defined.value_type || declared.kind != defined.kind {
            return Err(format!(
                "parameter {index} is ({:?}, {:?}) in the declaration and ({:?}, {:?}) in the definition",
                declared.value_type, declared.kind, defined.value_type, defined.kind
            ));
        }
    }
    let declaration_linkage = declaration_meta.map_or_else(Linkage::default, |meta| meta.linkage);
    let function_linkage = function_meta.map_or_else(Linkage::default, |meta| meta.linkage);
    let linkage_matches = declaration_linkage == function_linkage
        || (declaration_linkage == Linkage::External
            && matches!(function_linkage, Linkage::Weak | Linkage::LinkOnce));
    if !linkage_matches {
        return Err(format!(
            "the declaration has linkage {declaration_linkage:?} and the definition has {function_linkage:?}"
        ));
    }
    let declaration_convention =
        declaration_meta.map_or_else(CallingConvention::default, |meta| meta.calling_convention);
    let function_convention =
        function_meta.map_or_else(CallingConvention::default, |meta| meta.calling_convention);
    if declaration_convention != function_convention {
        return Err(format!(
            "the declaration has calling convention {declaration_convention:?} and the definition has {function_convention:?}"
        ));
    }
    Ok(())
}

/// Why two declarations of one name disagree on linkage or calling convention.
fn declaration_meta_matches(
    left: Option<&uast_semantic::DeclarationMeta>,
    right: Option<&uast_semantic::DeclarationMeta>,
) -> Result<(), String> {
    let left_linkage = left.map_or_else(Linkage::default, |meta| meta.linkage);
    let right_linkage = right.map_or_else(Linkage::default, |meta| meta.linkage);
    if left_linkage != right_linkage {
        return Err(format!(
            "their linkages are {left_linkage:?} and {right_linkage:?}"
        ));
    }
    let left_convention =
        left.map_or_else(CallingConvention::default, |meta| meta.calling_convention);
    let right_convention =
        right.map_or_else(CallingConvention::default, |meta| meta.calling_convention);
    if left_convention != right_convention {
        return Err(format!(
            "their calling conventions are {left_convention:?} and {right_convention:?}"
        ));
    }
    Ok(())
}

fn merge_map<K, V>(
    into: &mut BTreeMap<K, V>,
    incoming: BTreeMap<K, V>,
    what: &str,
) -> Result<(), TranslateError>
where
    K: Ord + std::fmt::Debug,
    V: PartialEq,
{
    for (key, value) in incoming {
        match into.get(&key) {
            Some(existing) if existing != &value => {
                return Err(TranslateError::new(format!(
                    "conflicting {what} values for {key:?}"
                )));
            }
            Some(_) => {}
            None => {
                into.insert(key, value);
            }
        }
    }
    Ok(())
}

fn merge_target_layout(
    into: &mut TargetLayout,
    incoming: TargetLayout,
) -> Result<(), TranslateError> {
    if *into == incoming {
        return Ok(());
    }
    let default = TargetLayout::default();
    if *into == default {
        *into = incoming;
        Ok(())
    } else if incoming == default {
        Ok(())
    } else {
        Err(TranslateError::new(
            "conflicting target layouts while merging lowered units",
        ))
    }
}

fn merge_text_encodings(
    into: &mut TextEncodings,
    incoming: TextEncodings,
) -> Result<(), TranslateError> {
    let default = TextEncodings::default();
    if incoming.program != into.program {
        if into.program == default.program {
            into.program = incoming.program;
        } else if incoming.program != default.program {
            return Err(TranslateError::new(
                "conflicting program text encodings while merging lowered units",
            ));
        }
    }
    for (function, encoding) in incoming.functions {
        match into.functions.get(&function) {
            Some(existing) if existing != &encoding => {
                return Err(TranslateError::new(format!(
                    "conflicting text encodings for function {function:?}"
                )));
            }
            Some(_) => {}
            None => {
                into.functions.insert(function, encoding);
            }
        }
    }
    for (function, parameters) in incoming.parameters {
        let target = into.parameters.entry(function.clone()).or_default();
        for (parameter, encoding) in parameters {
            match target.get(&parameter) {
                Some(existing) if existing != &encoding => {
                    return Err(TranslateError::new(format!(
                        "conflicting text encodings for parameter {parameter:?} of {function:?}"
                    )));
                }
                Some(_) => {}
                None => {
                    target.insert(parameter, encoding);
                }
            }
        }
    }
    Ok(())
}

fn remap_program(
    program: &mut Program,
    type_map: &[u32],
    module_offset: u32,
) -> Result<(), TranslateError> {
    for function in &mut program.functions {
        remap_function(function, type_map)?;
    }
    remap_statements(&mut program.body, type_map)?;
    for declaration in &mut program.declarations {
        for parameter in &mut declaration.parameters {
            remap_parameter(parameter, type_map)?;
        }
        remap_value_type(&mut declaration.return_type, type_map)?;
    }
    for definition in &mut program.types {
        remap_type_definition(definition, type_map)?;
    }
    for global in &mut program.globals {
        remap_value_type(&mut global.value_type, type_map)?;
        remap_expression(&mut global.value, type_map)?;
    }
    for member in &mut program.members {
        remap_type_id(&mut member.of, type_map)?;
    }
    for implementation in &mut program.implementations {
        remap_type_id(&mut implementation.interface, type_map)?;
        remap_type_id(&mut implementation.of, type_map)?;
    }
    for module in &mut program.modules {
        if let Some(parent) = &mut module.parent {
            offset_id(&mut parent.0, module_offset)?;
        }
        for import in &mut module.imports {
            if let Some(source) = &mut import.source_module {
                offset_id(&mut source.0, module_offset)?;
            }
        }
    }

    let fields = std::mem::take(&mut program.claims.fields);
    for (id, mut by_name) in fields {
        for value_type in by_name.values_mut() {
            remap_value_type(value_type, type_map)?;
        }
        let id = remapped_type_id(id, type_map)?;
        if program.claims.fields.insert(id, by_name).is_some() {
            return Err(TranslateError::new(format!(
                "conflicting field claims for type {}",
                id.0
            )));
        }
    }
    let tagged = std::mem::take(&mut program.claims.tagged);
    for (id, mut tagged_type) in tagged {
        remap_type_id(&mut tagged_type.interface, type_map)?;
        let id = remapped_type_id(id, type_map)?;
        if program.claims.tagged.insert(id, tagged_type).is_some() {
            return Err(TranslateError::new(format!(
                "conflicting tagged claims for type {}",
                id.0
            )));
        }
    }
    for dispatcher in program.claims.dispatchers.values_mut() {
        remap_type_id(&mut dispatcher.of, type_map)?;
    }
    for targets in program.claims.targets.values_mut() {
        for value_type in targets.iter_mut().flatten() {
            remap_value_type(value_type, type_map)?;
        }
    }
    for locals in program.claims.locals.values_mut() {
        for value_type in locals.values_mut() {
            remap_value_type(value_type, type_map)?;
        }
    }

    let type_meta = std::mem::take(&mut program.type_meta);
    for (id, mut meta) in type_meta {
        if let Some(module) = &mut meta.module {
            offset_id(&mut module.0, module_offset)?;
        }
        for super_type in &mut meta.super_types {
            remap_type_id(super_type, type_map)?;
        }
        remap_type_parameters(&mut meta.type_parameters, type_map)?;
        let id = remapped_type_id(id, type_map)?;
        if program.type_meta.insert(id, meta).is_some() {
            return Err(TranslateError::new(format!(
                "conflicting type metadata for type {}",
                id.0
            )));
        }
    }
    for meta in program.function_meta.values_mut() {
        if let Some(module) = &mut meta.module {
            offset_id(&mut module.0, module_offset)?;
        }
        remap_type_parameters(&mut meta.type_parameters, type_map)?;
        remap_effects(&mut meta.effects, type_map)?;
    }
    for meta in program.global_meta.values_mut() {
        if let Some(module) = &mut meta.module {
            offset_id(&mut module.0, module_offset)?;
        }
    }
    for meta in program.declaration_meta.values_mut() {
        if let Some(module) = &mut meta.module {
            offset_id(&mut module.0, module_offset)?;
        }
        remap_effects(&mut meta.effects, type_map)?;
    }
    Ok(())
}

fn offset_id(id: &mut u32, offset: u32) -> Result<(), TranslateError> {
    *id = id
        .checked_add(offset)
        .ok_or_else(|| TranslateError::new("module id overflow while merging"))?;
    Ok(())
}

fn remapped_type_id(id: TypeId, type_map: &[u32]) -> Result<TypeId, TranslateError> {
    type_map
        .get(id.0 as usize)
        .copied()
        .map(TypeId)
        .ok_or_else(|| TranslateError::new(format!("type id {} is out of range", id.0)))
}

fn remap_type_id(id: &mut TypeId, type_map: &[u32]) -> Result<(), TranslateError> {
    *id = remapped_type_id(*id, type_map)?;
    Ok(())
}

fn remap_value_type(value_type: &mut ValueType, type_map: &[u32]) -> Result<(), TranslateError> {
    match value_type {
        ValueType::Aggregate(id) | ValueType::Reference(id) => remap_type_id(id, type_map),
        _ => Ok(()),
    }
}

fn remap_type_parameters(
    parameters: &mut [uast_semantic::TypeParameter],
    type_map: &[u32],
) -> Result<(), TranslateError> {
    for parameter in parameters {
        for bound in &mut parameter.bounds {
            remap_type_id(bound, type_map)?;
        }
    }
    Ok(())
}

fn remap_effects(effects: &mut FunctionEffects, type_map: &[u32]) -> Result<(), TranslateError> {
    if let Some(yield_type) = &mut effects.yield_type {
        remap_value_type(yield_type, type_map)?;
    }
    if let Some(throws) = &mut effects.throws {
        remap_value_type(throws, type_map)?;
    }
    Ok(())
}

fn remap_parameter(parameter: &mut Parameter, type_map: &[u32]) -> Result<(), TranslateError> {
    remap_value_type(&mut parameter.value_type, type_map)?;
    if let Some(default) = &mut parameter.default {
        remap_expression(default, type_map)?;
    }
    Ok(())
}

fn remap_function(function: &mut Function, type_map: &[u32]) -> Result<(), TranslateError> {
    for parameter in &mut function.parameters {
        remap_parameter(parameter, type_map)?;
    }
    remap_value_type(&mut function.return_type, type_map)?;
    remap_statements(&mut function.body, type_map)
}

fn remap_type_definition(
    definition: &mut TypeDefinition,
    type_map: &[u32],
) -> Result<(), TranslateError> {
    match definition {
        TypeDefinition::Record { fields, .. } | TypeDefinition::Object { fields, .. } => {
            for field in fields {
                remap_value_type(&mut field.value_type, type_map)?;
            }
        }
        TypeDefinition::Array { element, .. }
        | TypeDefinition::List { element }
        | TypeDefinition::Run { element, .. }
        | TypeDefinition::Set { element, .. }
        | TypeDefinition::Channel { element, .. } => {
            remap_value_type(element, type_map)?;
        }
        TypeDefinition::Access { target, .. } => {
            remap_value_type(target, type_map)?;
        }
        TypeDefinition::Interface { methods, .. } => {
            for method in methods {
                for parameter in &mut method.parameters {
                    remap_parameter(parameter, type_map)?;
                }
                remap_value_type(&mut method.return_type, type_map)?;
            }
        }
        TypeDefinition::Enum {
            variants,
            discriminant,
            ..
        } => {
            for variant in variants {
                for field in &mut variant.fields {
                    remap_value_type(&mut field.value_type, type_map)?;
                }
            }
            if let Some(discriminant) = discriminant {
                remap_value_type(discriminant, type_map)?;
            }
        }
        TypeDefinition::Optional { value } | TypeDefinition::Future { output: value } => {
            remap_value_type(value, type_map)?;
        }
        TypeDefinition::Tuple { elements } => {
            for element in elements {
                remap_value_type(element, type_map)?;
            }
        }
        TypeDefinition::Mapping { key, value, .. } => {
            remap_value_type(key, type_map)?;
            remap_value_type(value, type_map)?;
        }
        TypeDefinition::Function {
            parameters,
            return_type,
            ..
        } => {
            for parameter in parameters {
                remap_value_type(parameter, type_map)?;
            }
            remap_value_type(return_type, type_map)?;
        }
        TypeDefinition::Cell { inner, .. } => {
            remap_value_type(inner, type_map)?;
        }
        TypeDefinition::Generator { yielded, returned } => {
            remap_value_type(yielded, type_map)?;
            remap_value_type(returned, type_map)?;
        }
        TypeDefinition::ThreadHandle { result } => {
            remap_value_type(result, type_map)?;
        }
        TypeDefinition::GenericInstance { base, arguments } => {
            remap_type_id(base, type_map)?;
            for argument in arguments {
                remap_value_type(argument, type_map)?;
            }
        }
    }
    Ok(())
}

fn remap_expressions(
    expressions: &mut [Expression],
    type_map: &[u32],
) -> Result<(), TranslateError> {
    for expression in expressions {
        remap_expression(expression, type_map)?;
    }
    Ok(())
}

fn remap_expression(expression: &mut Expression, type_map: &[u32]) -> Result<(), TranslateError> {
    match &mut expression.kind {
        ExpressionKind::Literal(_)
        | ExpressionKind::Name(_)
        | ExpressionKind::Function { .. }
        | ExpressionKind::Import { .. }
        | ExpressionKind::Bound { .. }
        | ExpressionKind::FunctionAddress { .. } => Ok(()),
        ExpressionKind::Binary { left, right, .. } => {
            remap_expression(left, type_map)?;
            remap_expression(right, type_map)
        }
        ExpressionKind::Unary { operand, .. } => remap_expression(operand, type_map),
        ExpressionKind::Call { arguments, .. } => remap_expressions(arguments, type_map),
        ExpressionKind::Convert { to, value } => {
            remap_value_type(to, type_map)?;
            remap_expression(value, type_map)
        }
        ExpressionKind::Load {
            value_type,
            address,
            ..
        } => {
            remap_value_type(value_type, type_map)?;
            remap_expression(address, type_map)
        }
        ExpressionKind::Field { value, .. } => remap_expression(value, type_map),
        ExpressionKind::Index { value, index } => {
            remap_expression(value, type_map)?;
            remap_expression(index, type_map)
        }
        ExpressionKind::Record {
            value_type, fields, ..
        } => {
            remap_value_type(value_type, type_map)?;
            for (_, field) in fields {
                remap_expression(field, type_map)?;
            }
            Ok(())
        }
        ExpressionKind::Array {
            value_type,
            elements,
            ..
        } => {
            remap_value_type(value_type, type_map)?;
            for (_, element) in elements {
                remap_expression(element, type_map)?;
            }
            Ok(())
        }
        ExpressionKind::Zero(value_type) => remap_value_type(value_type, type_map),
        ExpressionKind::Address(place) => remap_place(place, type_map),
        ExpressionKind::New {
            value_type, fields, ..
        } => {
            remap_value_type(value_type, type_map)?;
            for (_, field) in fields {
                remap_expression(field, type_map)?;
            }
            Ok(())
        }
        ExpressionKind::Sequence {
            value_type,
            elements,
            ..
        } => {
            remap_value_type(value_type, type_map)?;
            remap_expressions(elements, type_map)
        }
        ExpressionKind::Length { value, value_type } => {
            remap_expression(value, type_map)?;
            remap_value_type(value_type, type_map)
        }
        ExpressionKind::Map { entries } => {
            for (key, value) in entries {
                remap_expression(key, type_map)?;
                remap_expression(value, type_map)?;
            }
            Ok(())
        }
        ExpressionKind::Tuple { elements } => remap_expressions(elements, type_map),
        ExpressionKind::Invoke { callee, arguments } => {
            remap_expression(callee, type_map)?;
            for argument in arguments {
                remap_argument(argument, type_map)?;
            }
            Ok(())
        }
        ExpressionKind::Conditional {
            condition,
            then_value,
            else_value,
        } => {
            remap_expression(condition, type_map)?;
            remap_expression(then_value, type_map)?;
            remap_expression(else_value, type_map)
        }
        ExpressionKind::Slice {
            value,
            start,
            stop,
            step,
        } => {
            remap_expression(value, type_map)?;
            for bound in [start, stop, step].into_iter().flatten() {
                remap_expression(bound, type_map)?;
            }
            Ok(())
        }
        ExpressionKind::Namespace { body } => remap_statements(body, type_map),
        ExpressionKind::Class { bases, members, .. } => {
            remap_expressions(bases, type_map)?;
            remap_expression(members, type_map)
        }
        ExpressionKind::Assign { value, .. } => remap_expression(value, type_map),
        ExpressionKind::CallAddress {
            address,
            arguments,
            return_type,
        } => {
            remap_expression(address, type_map)?;
            remap_expressions(arguments, type_map)?;
            remap_value_type(return_type, type_map)
        }
        ExpressionKind::Target { reference } => remap_expression(reference, type_map),
        ExpressionKind::Own { value, value_type } => {
            remap_expression(value, type_map)?;
            remap_value_type(value_type, type_map)
        }
        ExpressionKind::Repeat {
            value,
            count,
            value_type,
        } => {
            remap_expression(value, type_map)?;
            remap_expression(count, type_map)?;
            remap_value_type(value_type, type_map)
        }
        ExpressionKind::Resize {
            place,
            count,
            value,
        } => {
            remap_place(place, type_map)?;
            remap_expression(count, type_map)?;
            remap_expression(value, type_map)
        }
        ExpressionKind::Text { value_type, .. } => remap_value_type(value_type, type_map),
        ExpressionKind::Measure { place, value_type }
        | ExpressionKind::Count { place, value_type }
        | ExpressionKind::Duplicate { place, value_type } => {
            remap_place(place, type_map)?;
            remap_value_type(value_type, type_map)
        }
        ExpressionKind::Move { place } => remap_place(place, type_map),
        ExpressionKind::Borrow { place, value_type } => {
            remap_place(place, type_map)?;
            remap_value_type(value_type, type_map)
        }
        ExpressionKind::CheckedBinary {
            left,
            right,
            result_type,
            ..
        } => {
            remap_expression(left, type_map)?;
            remap_expression(right, type_map)?;
            if let Some(result_type) = result_type {
                remap_value_type(result_type, type_map)?;
            }
            Ok(())
        }
        ExpressionKind::CheckedUnary {
            operand,
            result_type,
            ..
        } => {
            remap_expression(operand, type_map)?;
            if let Some(result_type) = result_type {
                remap_value_type(result_type, type_map)?;
            }
            Ok(())
        }
        ExpressionKind::Variant {
            value_type, fields, ..
        } => {
            remap_value_type(value_type, type_map)?;
            for (_, field) in fields {
                remap_expression(field, type_map)?;
            }
            Ok(())
        }
        ExpressionKind::Some { value_type, value } => {
            remap_value_type(value_type, type_map)?;
            remap_expression(value, type_map)
        }
        ExpressionKind::None { value_type } => remap_value_type(value_type, type_map),
        ExpressionKind::Closure { value_type, .. } => remap_value_type(value_type, type_map),
        ExpressionKind::CallValue { callee, arguments } => {
            remap_expression(callee, type_map)?;
            remap_expressions(arguments, type_map)
        }
        ExpressionKind::Share { value, value_type } => {
            remap_expression(value, type_map)?;
            remap_value_type(value_type, type_map)
        }
        ExpressionKind::CloneRef { reference } => remap_expression(reference, type_map),
        ExpressionKind::Downgrade {
            reference,
            value_type,
        }
        | ExpressionKind::Upgrade {
            reference,
            value_type,
        } => {
            remap_expression(reference, type_map)?;
            remap_value_type(value_type, type_map)
        }
        ExpressionKind::CellNew { value, value_type } => {
            remap_expression(value, type_map)?;
            remap_value_type(value_type, type_map)
        }
        ExpressionKind::CellGet { cell } => remap_expression(cell, type_map),
        ExpressionKind::CellSet { cell, value } => {
            remap_expression(cell, type_map)?;
            remap_expression(value, type_map)
        }
        ExpressionKind::IsInstance { value, target } => {
            remap_expression(value, type_map)?;
            remap_value_type(target, type_map)
        }
        ExpressionKind::Downcast {
            value,
            target,
            result_type,
        } => {
            remap_expression(value, type_map)?;
            remap_value_type(target, type_map)?;
            remap_value_type(result_type, type_map)
        }
        ExpressionKind::Await { future } => remap_expression(future, type_map),
        ExpressionKind::Yield { value } => remap_expression(value, type_map),
        ExpressionKind::Atomic {
            address,
            value,
            expected,
            value_type,
            ..
        } => {
            remap_expression(address, type_map)?;
            if let Some(value) = value {
                remap_expression(value, type_map)?;
            }
            if let Some(expected) = expected {
                remap_expression(expected, type_map)?;
            }
            remap_value_type(value_type, type_map)
        }
        ExpressionKind::VolatileLoad {
            value_type,
            address,
            ..
        } => {
            remap_value_type(value_type, type_map)?;
            remap_expression(address, type_map)
        }
        ExpressionKind::Spawn {
            callee,
            arguments,
            result_type,
        } => {
            remap_expression(callee, type_map)?;
            remap_expressions(arguments, type_map)?;
            remap_value_type(result_type, type_map)
        }
        ExpressionKind::Join { handle } => remap_expression(handle, type_map),
        ExpressionKind::ChannelNew { value_type } => remap_value_type(value_type, type_map),
        ExpressionKind::Send { channel, value } => {
            remap_expression(channel, type_map)?;
            remap_expression(value, type_map)
        }
        ExpressionKind::Receive {
            channel,
            result_type,
        } => {
            remap_expression(channel, type_map)?;
            remap_value_type(result_type, type_map)
        }
        ExpressionKind::TypedTuple {
            value_type,
            elements,
        } => {
            remap_value_type(value_type, type_map)?;
            remap_expressions(elements, type_map)
        }
        ExpressionKind::TypedMap {
            value_type,
            entries,
        } => {
            remap_value_type(value_type, type_map)?;
            for (key, value) in entries {
                remap_expression(key, type_map)?;
                remap_expression(value, type_map)?;
            }
            Ok(())
        }
        ExpressionKind::SetLiteral {
            value_type,
            elements,
        } => {
            remap_value_type(value_type, type_map)?;
            remap_expressions(elements, type_map)
        }
        ExpressionKind::MapGet {
            map,
            key,
            result_type,
        } => {
            remap_expression(map, type_map)?;
            remap_expression(key, type_map)?;
            remap_value_type(result_type, type_map)
        }
        ExpressionKind::MapContains { container, key } => {
            remap_expression(container, type_map)?;
            remap_expression(key, type_map)
        }
        ExpressionKind::ContainerLen {
            container,
            value_type,
        } => {
            remap_expression(container, type_map)?;
            remap_value_type(value_type, type_map)
        }
    }
}

fn remap_argument(argument: &mut Argument, type_map: &[u32]) -> Result<(), TranslateError> {
    match argument {
        Argument::Positional(expression)
        | Argument::Keyword(_, expression)
        | Argument::Spread(expression)
        | Argument::SpreadKeywords(expression) => remap_expression(expression, type_map),
    }
}

fn remap_place(place: &mut Place, type_map: &[u32]) -> Result<(), TranslateError> {
    for projection in &mut place.path {
        if let Projection::Index(index) = projection {
            remap_expression(index, type_map)?;
        }
    }
    Ok(())
}

fn remap_statements(statements: &mut [Statement], type_map: &[u32]) -> Result<(), TranslateError> {
    for statement in statements {
        remap_statement(statement, type_map)?;
    }
    Ok(())
}

fn remap_statement(statement: &mut Statement, type_map: &[u32]) -> Result<(), TranslateError> {
    match statement {
        Statement::Let {
            value_type, value, ..
        } => {
            if let Some(value_type) = value_type {
                remap_value_type(value_type, type_map)?;
            }
            remap_expression(value, type_map)
        }
        Statement::Assign { value, .. } => remap_expression(value, type_map),
        Statement::Set { place, value, .. } => {
            remap_place(place, type_map)?;
            remap_expression(value, type_map)
        }
        Statement::Push { list, value } => {
            remap_expression(list, type_map)?;
            remap_expression(value, type_map)
        }
        Statement::If {
            condition,
            then_body,
            else_body,
        } => {
            remap_expression(condition, type_map)?;
            remap_statements(then_body, type_map)?;
            remap_statements(else_body, type_map)
        }
        Statement::While {
            condition, body, ..
        } => {
            remap_expression(condition, type_map)?;
            remap_statements(body, type_map)
        }
        Statement::Return { value }
        | Statement::Assert { condition: value }
        | Statement::Evaluate { value }
        | Statement::TypedRaise { value } => remap_expression(value, type_map),
        Statement::Print { values } => remap_expressions(values, type_map),
        Statement::Store { address, value, .. }
        | Statement::VolatileStore { address, value, .. } => {
            remap_expression(address, type_map)?;
            remap_expression(value, type_map)
        }
        Statement::Break { .. }
        | Statement::Continue { .. }
        | Statement::Goto { .. }
        | Statement::Label { .. }
        | Statement::Unbind { .. }
        | Statement::Fence { .. } => Ok(()),
        Statement::ForEach { iterable, body, .. } => {
            remap_expression(iterable, type_map)?;
            remap_statements(body, type_map)
        }
        Statement::Try {
            body,
            handlers,
            else_body,
            finally_body,
        } => {
            remap_statements(body, type_map)?;
            for handler in handlers {
                if let Some(matches) = &mut handler.matches {
                    remap_expression(matches, type_map)?;
                }
                remap_statements(&mut handler.body, type_map)?;
            }
            remap_statements(else_body, type_map)?;
            remap_statements(finally_body, type_map)
        }
        Statement::Raise { value } => {
            if let Some(value) = value {
                remap_expression(value, type_map)?;
            }
            Ok(())
        }
        Statement::Remove { container, key } | Statement::ContainerRemove { container, key } => {
            remap_expression(container, type_map)?;
            remap_expression(key, type_map)
        }
        Statement::Spread { from, .. } => remap_expression(from, type_map),
        Statement::Match { scrutinee, arms } => {
            remap_expression(scrutinee, type_map)?;
            for arm in arms {
                if let Some(guard) = &mut arm.guard {
                    remap_expression(guard, type_map)?;
                }
                remap_statements(&mut arm.body, type_map)?;
            }
            Ok(())
        }
        Statement::Defer { body } => remap_statements(body, type_map),
        Statement::TypedTry {
            body,
            handlers,
            finally_body,
        } => {
            remap_statements(body, type_map)?;
            for handler in handlers {
                if let Some(exception_type) = &mut handler.exception_type {
                    remap_value_type(exception_type, type_map)?;
                }
                remap_statements(&mut handler.body, type_map)?;
            }
            remap_statements(finally_body, type_map)?;
            Ok(())
        }
        Statement::MapInsert { map, key, value } => {
            remap_expression(map, type_map)?;
            remap_expression(key, type_map)?;
            remap_expression(value, type_map)
        }
        Statement::SetInsert { set, value } => {
            remap_expression(set, type_map)?;
            remap_expression(value, type_map)
        }
        Statement::Select { arms, default_body } => {
            for arm in arms {
                remap_expression(&mut arm.channel, type_map)?;
                if let Some(send_value) = &mut arm.send_value {
                    remap_expression(send_value, type_map)?;
                }
                remap_statements(&mut arm.body, type_map)?;
            }
            if let Some(default_body) = default_body {
                remap_statements(default_body, type_map)?;
            }
            Ok(())
        }
    }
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
    let mut emitted_files: Vec<(PathBuf, &EmittedFile)> = Vec::with_capacity(emitted.len());
    let mut emitted_paths: HashSet<PathBuf> = HashSet::new();
    for file in emitted {
        let relative = normalize_relative(Path::new(&file.path)).map_err(|reason| {
            TranslateError::new(format!("invalid emitted path {:?}: {reason}", file.path))
        })?;
        if !emitted_paths.insert(relative.clone()) {
            return Err(TranslateError::new(format!(
                "duplicate emitted path {}",
                relative.display()
            )));
        }
        emitted_files.push((relative, file));
    }

    let mut copy_plan: Vec<(&Path, PathBuf)> = Vec::with_capacity(copies.len());
    let mut destinations: HashSet<PathBuf> = HashSet::new();
    for copy in copies {
        let relative = normalize_relative(Path::new(&copy.destination)).map_err(|reason| {
            TranslateError::new(format!(
                "invalid copy destination {:?}: {reason}",
                copy.destination
            ))
        })?;
        if emitted_paths.contains(&relative) {
            return Err(TranslateError::new(format!(
                "copy destination {} collides with an emitted file",
                relative.display()
            )));
        }
        if !destinations.insert(relative.clone()) {
            return Err(TranslateError::new(format!(
                "duplicate copy destination {}",
                relative.display()
            )));
        }
        let destination = request.output.join(&relative);
        if lexical_absolute(&copy.source) == lexical_absolute(&destination) {
            return Err(TranslateError::new(format!(
                "refusing to copy {} onto itself",
                copy.source.display()
            )));
        }
        copy_plan.push((&copy.source, destination));
    }

    std::fs::create_dir_all(&request.output).map_err(|error| {
        TranslateError::new(format!(
            "cannot create output directory {}: {error}",
            request.output.display()
        ))
    })?;
    for (relative, file) in emitted_files {
        let path = request.output.join(&relative);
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
    for (source, destination) in copy_plan {
        if let Some(parent) = destination.parent() {
            std::fs::create_dir_all(parent).map_err(|error| {
                TranslateError::new(format!(
                    "cannot create directory {}: {error}",
                    parent.display()
                ))
            })?;
        }
        std::fs::copy(source, &destination).map_err(|error| {
            TranslateError::new(format!(
                "cannot copy {} to {}: {error}",
                source.display(),
                destination.display()
            ))
        })?;
    }
    Ok(())
}

fn normalize_emitted(emitted: &mut [EmittedFile]) -> Result<(), TranslateError> {
    for file in emitted {
        let relative = normalize_relative(Path::new(&file.path)).map_err(|reason| {
            TranslateError::new(format!("invalid emitted path {:?}: {reason}", file.path))
        })?;
        file.path = relative.to_string_lossy().into_owned();
    }
    Ok(())
}

/// A relative path with `.` components removed and `..` resolved lexically.
///
/// Absolute paths and paths that climb above the root are rejected.
fn normalize_relative(path: &Path) -> Result<PathBuf, String> {
    if path.as_os_str().is_empty() {
        return Err("path is empty".to_string());
    }
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(_) | Component::RootDir => {
                return Err(format!("path {} is absolute", path.display()));
            }
            Component::CurDir => {}
            Component::ParentDir => {
                if !normalized.pop() {
                    return Err(format!("path {} escapes the root", path.display()));
                }
            }
            Component::Normal(part) => normalized.push(part),
        }
    }
    if normalized.as_os_str().is_empty() {
        return Err(format!("path {} names no file", path.display()));
    }
    Ok(normalized)
}

fn lexical_absolute(path: &Path) -> PathBuf {
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(path)
    };
    let mut normalized = PathBuf::new();
    for component in joined.components() {
        match component {
            Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
            Component::RootDir => normalized.push(Path::new("/")),
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            Component::Normal(part) => normalized.push(part),
        }
    }
    normalized
}

fn output_relative_to_root(root: &Path, output: &Path) -> Option<PathBuf> {
    let root = lexical_absolute(root);
    let output = lexical_absolute(output);
    output
        .strip_prefix(&root)
        .ok()
        .filter(|relative| !relative.as_os_str().is_empty())
        .map(Path::to_path_buf)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LanguageId;
    use uast_core::Span;
    use uast_rustgen::compile_program;
    use uast_semantic::{
        BinaryOp, Capture, CaptureKind, CaptureMode, DeclarationKind, DeclarationMeta, Field,
        FunctionMeta, Global, GlobalInit, GlobalMeta, Hold, InterfaceMethod, Linkage, Literal,
        Module, ModuleId, ModuleImport, Signedness, TypeMeta, UnaryOp,
    };

    const I32: ValueType = ValueType::Fixed {
        bits: 32,
        signedness: Signedness::Signed,
    };

    fn unit(path: &str, program: Program) -> LoweredUnit {
        LoweredUnit::new(LanguageId::Other("synthetic".into()), path, program)
    }

    fn literal(value: &str) -> Expression {
        Expression::new(
            ExpressionKind::Literal(Literal::Fixed {
                value: value.into(),
                bits: 32,
                signedness: Signedness::Signed,
            }),
            Span::EMPTY,
        )
    }

    fn module(name: &str, parent: Option<ModuleId>, imports: Vec<ModuleImport>) -> Module {
        Module {
            name: name.into(),
            parent,
            visibility: Default::default(),
            imports,
        }
    }

    fn record(name: &str, fields: Vec<Field>) -> TypeDefinition {
        TypeDefinition::Record {
            name: name.into(),
            fields,
            overlapping: false,
            span: Span::EMPTY,
        }
    }

    #[test]
    fn merges_cross_file_types_modules_and_type_id_keyed_claims() {
        let mut first = Program {
            types: vec![record(
                "Point",
                vec![Field {
                    name: "x".into(),
                    value_type: I32,
                }],
            )],
            modules: vec![module("alpha", None, Vec::new())],
            functions: vec![Function {
                name: "make".into(),
                parameters: Vec::new(),
                return_type: ValueType::Aggregate(TypeId(0)),
                body: vec![Statement::Return {
                    value: Expression::new(
                        ExpressionKind::Zero(ValueType::Aggregate(TypeId(0))),
                        Span::EMPTY,
                    ),
                }],
                span: Span::EMPTY,
            }],
            ..Program::default()
        };
        first
            .claims
            .fields
            .insert(TypeId(0), BTreeMap::from([("x".to_string(), I32)]));
        first.type_meta.insert(
            TypeId(0),
            TypeMeta {
                module: Some(ModuleId(0)),
                ..TypeMeta::default()
            },
        );
        first.function_meta.insert(
            "make".to_string(),
            FunctionMeta {
                module: Some(ModuleId(0)),
                ..FunctionMeta::default()
            },
        );

        let mut second = Program {
            types: vec![record(
                "Pair",
                vec![Field {
                    name: "y".into(),
                    value_type: I32,
                }],
            )],
            modules: vec![
                module("beta_root", None, Vec::new()),
                module(
                    "beta_child",
                    Some(ModuleId(0)),
                    vec![ModuleImport {
                        source_module: Some(ModuleId(0)),
                        external_path: None,
                        symbol: None,
                        alias: None,
                    }],
                ),
            ],
            functions: vec![Function {
                name: "consume".into(),
                parameters: vec![Parameter::new(
                    "pair",
                    ValueType::Aggregate(TypeId(0)),
                    Span::EMPTY,
                )],
                return_type: I32,
                body: vec![Statement::Return {
                    value: literal("0"),
                }],
                span: Span::EMPTY,
            }],
            ..Program::default()
        };
        second
            .claims
            .fields
            .insert(TypeId(0), BTreeMap::from([("y".to_string(), I32)]));
        second.type_meta.insert(
            TypeId(0),
            TypeMeta {
                module: Some(ModuleId(1)),
                ..TypeMeta::default()
            },
        );
        second.function_meta.insert(
            "consume".to_string(),
            FunctionMeta {
                module: Some(ModuleId(1)),
                ..FunctionMeta::default()
            },
        );

        let (program, _, _) = merge_units(&[unit("a.syn", first), unit("b.syn", second)])
            .expect("cross-file merge succeeds");
        assert!(
            program.check().is_ok(),
            "merged program must check: {:?}",
            program.check()
        );
        assert_eq!(program.types.len(), 2);
        assert_eq!(
            program.functions[0].return_type,
            ValueType::Aggregate(TypeId(0))
        );
        assert_eq!(
            program.functions[1].parameters[0].value_type,
            ValueType::Aggregate(TypeId(1))
        );
        assert_eq!(program.claims.fields.len(), 2);
        assert!(program.claims.fields.contains_key(&TypeId(0)));
        assert!(program.claims.fields.contains_key(&TypeId(1)));
        assert_eq!(program.type_meta[&TypeId(0)].module, Some(ModuleId(0)));
        assert_eq!(program.type_meta[&TypeId(1)].module, Some(ModuleId(2)));
        assert_eq!(program.function_meta["make"].module, Some(ModuleId(0)));
        assert_eq!(program.function_meta["consume"].module, Some(ModuleId(2)));
        assert_eq!(program.modules.len(), 3);
        assert_eq!(program.modules[2].parent, Some(ModuleId(1)));
        assert_eq!(
            program.modules[2].imports[0].source_module,
            Some(ModuleId(1))
        );
    }

    #[test]
    fn merges_units_with_differing_first_record_definitions() {
        let read_field = |function: &str, parameter: &str, field: &str| Function {
            name: function.into(),
            parameters: vec![Parameter::new(
                parameter,
                ValueType::Aggregate(TypeId(0)),
                Span::EMPTY,
            )],
            return_type: I32,
            body: vec![Statement::Return {
                value: Expression::new(
                    ExpressionKind::Field {
                        value: Box::new(Expression::new(
                            ExpressionKind::Name(parameter.into()),
                            Span::EMPTY,
                        )),
                        field: field.into(),
                    },
                    Span::EMPTY,
                ),
            }],
            span: Span::EMPTY,
        };
        let mut first = Program {
            types: vec![record(
                "Point",
                vec![Field {
                    name: "x".into(),
                    value_type: I32,
                }],
            )],
            functions: vec![read_field("read_point", "point", "x")],
            ..Program::default()
        };
        first
            .claims
            .fields
            .insert(TypeId(0), BTreeMap::from([("x".to_string(), I32)]));
        let mut second = Program {
            types: vec![record(
                "Rectangle",
                vec![
                    Field {
                        name: "width".into(),
                        value_type: I32,
                    },
                    Field {
                        name: "height".into(),
                        value_type: I32,
                    },
                ],
            )],
            functions: vec![read_field("read_rectangle", "rectangle", "width")],
            ..Program::default()
        };
        second.claims.fields.insert(
            TypeId(0),
            BTreeMap::from([("width".to_string(), I32), ("height".to_string(), I32)]),
        );

        let (program, _, _) =
            merge_units(&[unit("point.syn", first), unit("rectangle.syn", second)])
                .expect("merge succeeds");
        assert!(
            program.check().is_ok(),
            "merged program must check: {:?}",
            program.check()
        );
        let point = program
            .functions
            .iter()
            .find(|function| function.name == "read_point")
            .expect("read_point merged");
        let rectangle = program
            .functions
            .iter()
            .find(|function| function.name == "read_rectangle")
            .expect("read_rectangle merged");
        let ValueType::Aggregate(point_id) = point.parameters[0].value_type else {
            panic!("read_point must take a record");
        };
        let ValueType::Aggregate(rectangle_id) = rectangle.parameters[0].value_type else {
            panic!("read_rectangle must take a record");
        };
        assert_ne!(point_id, rectangle_id);
        assert!(matches!(
            program.definition(point_id),
            Some(TypeDefinition::Record { name, .. }) if name == "Point"
        ));
        assert!(matches!(
            program.definition(rectangle_id),
            Some(TypeDefinition::Record { name, .. }) if name == "Rectangle"
        ));
        assert!(program.field_offset(point_id, "x").is_some());
        assert!(program.field_offset(point_id, "width").is_none());
        assert!(program.field_offset(rectangle_id, "width").is_some());
        assert!(program.field_offset(rectangle_id, "x").is_none());
        assert_eq!(
            program.claims.fields.get(&point_id),
            Some(&BTreeMap::from([("x".to_string(), I32)]))
        );
        assert_eq!(
            program.claims.fields.get(&rectangle_id),
            Some(&BTreeMap::from([
                ("width".to_string(), I32),
                ("height".to_string(), I32),
            ]))
        );
    }

    #[test]
    fn reconciles_declarations_and_functions_across_files() {
        let declaration = Declaration {
            name: "helper".into(),
            parameters: vec![Parameter::new("value", I32, Span::EMPTY)],
            return_type: I32,
            span: Span::EMPTY,
            kind: DeclarationKind::Function,
        };
        let external = Declaration {
            name: "external".into(),
            parameters: vec![Parameter::new("value", I32, Span::EMPTY)],
            return_type: I32,
            span: Span::EMPTY,
            kind: DeclarationKind::Function,
        };
        let caller = Function {
            name: "caller".into(),
            parameters: Vec::new(),
            return_type: I32,
            body: vec![Statement::Return {
                value: Expression::new(
                    ExpressionKind::Call {
                        function: "helper".into(),
                        arguments: vec![literal("1")],
                    },
                    Span::EMPTY,
                ),
            }],
            span: Span::EMPTY,
        };
        let first = Program {
            declarations: vec![declaration, external.clone()],
            functions: vec![caller],
            ..Program::default()
        };
        let second = Program {
            functions: vec![Function {
                name: "helper".into(),
                parameters: vec![Parameter::new("value", I32, Span::EMPTY)],
                return_type: I32,
                body: vec![Statement::Return {
                    value: Expression::new(ExpressionKind::Name("value".into()), Span::EMPTY),
                }],
                span: Span::EMPTY,
            }],
            declarations: vec![external],
            ..Program::default()
        };

        let (program, _, _) = merge_units(&[unit("decl.syn", first), unit("def.syn", second)])
            .expect("declaration and definition reconcile");
        assert!(
            program.check().is_ok(),
            "merged program must check: {:?}",
            program.check()
        );
        let mut functions: Vec<&str> = program
            .functions
            .iter()
            .map(|function| function.name.as_str())
            .collect();
        functions.sort();
        assert_eq!(functions, ["caller", "helper"]);
        let declarations: Vec<&str> = program
            .declarations
            .iter()
            .map(|declaration| declaration.name.as_str())
            .collect();
        assert_eq!(declarations, ["external"]);
    }

    #[test]
    fn rejects_declaration_incompatible_with_definition() {
        let declaration = |kind: DeclarationKind,
                           parameters: Vec<Parameter>,
                           return_type: ValueType| Declaration {
            name: "helper".into(),
            parameters,
            return_type,
            span: Span::EMPTY,
            kind,
        };
        let function = |parameters: Vec<Parameter>, return_type: ValueType| Function {
            name: "helper".into(),
            parameters,
            return_type,
            body: Vec::new(),
            span: Span::EMPTY,
        };
        let with_declaration = |declaration: Declaration, meta: DeclarationMeta| -> Program {
            let mut program = Program {
                declarations: vec![declaration],
                ..Program::default()
            };
            program.declaration_meta.insert("helper".into(), meta);
            program
        };
        let with_definition = |function: Function, meta: FunctionMeta| -> Program {
            let mut program = Program {
                functions: vec![function],
                ..Program::default()
            };
            program.function_meta.insert("helper".into(), meta);
            program
        };
        let expect_error = |declarations: Program, definitions: Program, expected: &str| {
            for units in [
                [
                    unit("decl.syn", declarations.clone()),
                    unit("def.syn", definitions.clone()),
                ],
                [unit("def.syn", definitions), unit("decl.syn", declarations)],
            ] {
                let error =
                    merge_units(&units).expect_err("incompatible declaration must be refused");
                let text = error.to_string();
                assert!(
                    text.contains("incompatible") && text.contains(expected),
                    "{text}"
                );
            }
        };

        let default_declaration = DeclarationMeta::default();
        expect_error(
            with_declaration(
                declaration(DeclarationKind::Function, Vec::new(), I32),
                default_declaration.clone(),
            ),
            with_definition(
                function(Vec::new(), ValueType::Unit),
                FunctionMeta::default(),
            ),
            "return type",
        );
        expect_error(
            with_declaration(
                declaration(
                    DeclarationKind::Function,
                    vec![Parameter::new("value", I32, Span::EMPTY)],
                    I32,
                ),
                default_declaration.clone(),
            ),
            with_definition(function(Vec::new(), I32), FunctionMeta::default()),
            "parameters",
        );
        expect_error(
            with_declaration(
                declaration(DeclarationKind::Constant, Vec::new(), I32),
                default_declaration,
            ),
            with_definition(function(Vec::new(), I32), FunctionMeta::default()),
            "not a function",
        );
        expect_error(
            with_declaration(
                declaration(DeclarationKind::Function, Vec::new(), I32),
                DeclarationMeta {
                    linkage: Linkage::External,
                    ..DeclarationMeta::default()
                },
            ),
            with_definition(function(Vec::new(), I32), FunctionMeta::default()),
            "linkage",
        );
        expect_error(
            with_declaration(
                declaration(DeclarationKind::Function, Vec::new(), I32),
                DeclarationMeta {
                    linkage: Linkage::External,
                    ..DeclarationMeta::default()
                },
            ),
            with_declaration(
                declaration(DeclarationKind::Function, Vec::new(), I32),
                DeclarationMeta::default(),
            ),
            "linkage",
        );

        let definition_with_body = |value: &str, linkage: Linkage| {
            let mut program = with_definition(
                function(Vec::new(), I32),
                FunctionMeta {
                    linkage,
                    ..FunctionMeta::default()
                },
            );
            program.functions[0].body = vec![Statement::Return {
                value: literal(value),
            }];
            program
        };
        let error = merge_units(&[
            unit("a.syn", definition_with_body("1", Linkage::External)),
            unit("b.syn", definition_with_body("2", Linkage::External)),
        ])
        .expect_err("two different definitions must be refused");
        assert!(error.to_string().contains("conflicting definitions"));
        let error = merge_units(&[
            unit("a.syn", definition_with_body("1", Linkage::External)),
            unit("b.syn", definition_with_body("1", Linkage::External)),
        ])
        .expect_err("two definitions of one shared function must be refused");
        assert!(error.to_string().contains("multiple"));

        let (merged, _, _) = merge_units(&[
            unit("a.syn", definition_with_body("1", Linkage::Internal)),
            unit("b.syn", definition_with_body("2", Linkage::Internal)),
        ])
        .expect("two file-local definitions of one name must both be kept");
        let mut names: Vec<&str> = merged
            .functions
            .iter()
            .map(|function| function.name.as_str())
            .collect();
        names.sort();
        assert_eq!(names.len(), 2);
        assert_ne!(names[0], names[1]);
        assert!(names.iter().all(|name| *name != "helper"), "{names:?}");
        assert_eq!(merged.function_meta.len(), 2);
        assert!(
            names
                .iter()
                .all(|name| merged.function_meta.contains_key(*name))
        );
    }

    #[test]
    fn external_declaration_accepts_weak_and_link_once_definitions() {
        let declaration = || Declaration {
            name: "helper".into(),
            parameters: vec![Parameter::new("value", I32, Span::EMPTY)],
            return_type: I32,
            span: Span::EMPTY,
            kind: DeclarationKind::Function,
        };
        let with_declaration = || {
            let mut program = Program {
                declarations: vec![declaration()],
                ..Program::default()
            };
            program.declaration_meta.insert(
                "helper".into(),
                DeclarationMeta {
                    linkage: Linkage::External,
                    ..DeclarationMeta::default()
                },
            );
            program
        };
        let with_definition = |linkage: Linkage| {
            let mut program = Program {
                functions: vec![Function {
                    name: "helper".into(),
                    parameters: vec![Parameter::new("value", I32, Span::EMPTY)],
                    return_type: I32,
                    body: vec![Statement::Return {
                        value: Expression::new(ExpressionKind::Name("value".into()), Span::EMPTY),
                    }],
                    span: Span::EMPTY,
                }],
                ..Program::default()
            };
            program.function_meta.insert(
                "helper".into(),
                FunctionMeta {
                    linkage,
                    ..FunctionMeta::default()
                },
            );
            program
        };
        for linkage in [Linkage::Weak, Linkage::LinkOnce] {
            for units in [
                [
                    unit("decl.syn", with_declaration()),
                    unit("def.syn", with_definition(linkage)),
                ],
                [
                    unit("def.syn", with_definition(linkage)),
                    unit("decl.syn", with_declaration()),
                ],
            ] {
                let (merged, _, _) = merge_units(&units).unwrap_or_else(|error| {
                    panic!("{linkage:?} definition must satisfy declaration: {error}")
                });
                assert!(
                    merged.check().is_ok(),
                    "merged program must check: {:?}",
                    merged.check()
                );
                assert_eq!(merged.functions.len(), 1);
                assert_eq!(merged.functions[0].name, "helper");
                assert!(merged.declarations.is_empty());
                assert_eq!(merged.function_meta["helper"].linkage, linkage);
            }
        }
        for units in [
            [
                unit("decl.syn", with_declaration()),
                unit("def.syn", with_definition(Linkage::Internal)),
            ],
            [
                unit("def.syn", with_definition(Linkage::Internal)),
                unit("decl.syn", with_declaration()),
            ],
        ] {
            let error = merge_units(&units)
                .expect_err("an internal definition cannot satisfy an external declaration");
            let text = error.to_string();
            assert!(
                text.contains("incompatible") && text.contains("linkage"),
                "{text}"
            );
        }
    }

    #[test]
    fn write_output_rejects_invalid_copy_destinations_without_writing() {
        let base =
            std::env::temp_dir().join(format!("uast-translate-write-{}", std::process::id()));
        let root = base.join("src");
        let output = base.join("out");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("asset.txt"), "data\n").unwrap();

        let request = TranslateRequest::new(&root, &output, "write");
        let copies = [CopyEntry::new(root.join("asset.txt"), "/outside/asset.txt")];
        let error =
            write_output(&request, &[], &copies).expect_err("absolute destination must be refused");
        assert!(error.to_string().contains("absolute"), "{error}");
        assert!(!output.exists());

        let copies = [CopyEntry::new(root.join("asset.txt"), "asset.txt")];
        let error = write_output(&TranslateRequest::new(&root, &root, "write"), &[], &copies)
            .expect_err("copy onto itself must be refused");
        assert!(error.to_string().contains("onto itself"), "{error}");
        assert_eq!(
            std::fs::read_to_string(root.join("asset.txt")).unwrap(),
            "data\n"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    fn counter_program(body: Vec<Statement>) -> Program {
        let mut program = Program {
            globals: vec![Global {
                name: "counter".into(),
                value_type: I32,
                value: literal("0"),
                span: Span::EMPTY,
                constant: false,
            }],
            functions: vec![Function {
                name: "touch".into(),
                parameters: Vec::new(),
                return_type: I32,
                body,
                span: Span::EMPTY,
            }],
            ..Program::default()
        };
        program.global_meta.insert(
            "counter".into(),
            GlobalMeta {
                linkage: Linkage::Internal,
                ..GlobalMeta::default()
            },
        );
        program
    }

    #[test]
    fn file_local_globals_of_different_units_stay_distinct() {
        let mut writer = counter_program(vec![
            Statement::Assign {
                name: "counter".into(),
                value: Expression::new(
                    ExpressionKind::Binary {
                        op: BinaryOp::Add,
                        left: Box::new(Expression::new(
                            ExpressionKind::Name("counter".into()),
                            Span::EMPTY,
                        )),
                        right: Box::new(literal("1")),
                    },
                    Span::EMPTY,
                ),
                span: Span::EMPTY,
            },
            Statement::Return {
                value: Expression::new(ExpressionKind::Name("counter".into()), Span::EMPTY),
            },
        ]);
        writer.functions[0].name = "bump".into();
        let mut reader = counter_program(vec![Statement::Return {
            value: Expression::new(ExpressionKind::Name("counter".into()), Span::EMPTY),
        }]);
        reader.functions[0].name = "read".into();

        let (program, _, _) =
            merge_units(&[unit("writer.syn", writer), unit("reader.syn", reader)])
                .expect("file-local globals reconcile as separate variables");
        assert!(
            program.check().is_ok(),
            "merged program must check: {:?}",
            program.check()
        );

        let names: Vec<String> = program
            .globals
            .iter()
            .map(|global| global.name.clone())
            .collect();
        assert_eq!(names.len(), 2);
        assert_ne!(names[0], names[1]);
        assert!(names.iter().all(|name| name != "counter"));
        assert_eq!(program.global_meta.len(), 2);
        assert!(
            names
                .iter()
                .all(|name| program.global_meta.contains_key(name))
        );
        let tree = compile_program(&program, &HashSet::new(), None, "split")
            .expect("merged program compiles");
        let files = render_crate(&tree).expect("merged program renders");
        let rendered: String = files
            .iter()
            .map(|(_, contents)| contents.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        for name in &names {
            assert!(rendered.contains(name), "rendered crate must name {name}");
        }

        let bump = program
            .functions
            .iter()
            .find(|function| function.name == "bump")
            .expect("bump merged");
        let read = program
            .functions
            .iter()
            .find(|function| function.name == "read")
            .expect("read merged");
        let bumped = match &bump.body[0] {
            Statement::Assign { name, .. } => name.clone(),
            other => panic!("expected assign, got {other:?}"),
        };
        let read_name = match &read.body[0] {
            Statement::Return { value } => match &value.kind {
                ExpressionKind::Name(name) => name.clone(),
                other => panic!("expected name, got {other:?}"),
            },
            other => panic!("expected return, got {other:?}"),
        };
        assert_ne!(
            bumped, read_name,
            "each unit must refer to its own private global"
        );
        assert!(names.contains(&bumped));
        assert!(names.contains(&read_name));
        let bump_return = match &bump.body[1] {
            Statement::Return { value } => match &value.kind {
                ExpressionKind::Name(name) => name.clone(),
                other => panic!("expected name, got {other:?}"),
            },
            other => panic!("expected return, got {other:?}"),
        };
        assert_eq!(bump_return, bumped);
    }

    #[test]
    fn file_local_functions_of_different_units_stay_distinct() {
        let helper_unit = |value: &str, caller_name: &str| {
            let mut program = Program {
                functions: vec![
                    Function {
                        name: "helper".into(),
                        parameters: Vec::new(),
                        return_type: I32,
                        body: vec![Statement::Return {
                            value: literal(value),
                        }],
                        span: Span::EMPTY,
                    },
                    Function {
                        name: caller_name.into(),
                        parameters: Vec::new(),
                        return_type: I32,
                        body: vec![Statement::Return {
                            value: Expression::new(
                                ExpressionKind::Call {
                                    function: "helper".into(),
                                    arguments: Vec::new(),
                                },
                                Span::EMPTY,
                            ),
                        }],
                        span: Span::EMPTY,
                    },
                ],
                ..Program::default()
            };
            program.function_meta.insert(
                "helper".into(),
                FunctionMeta {
                    linkage: Linkage::Internal,
                    ..FunctionMeta::default()
                },
            );
            program
        };
        let (program, _, _) = merge_units(&[
            unit("first.syn", helper_unit("1", "from_first")),
            unit("second.syn", helper_unit("2", "from_second")),
        ])
        .expect("file-local functions of different units stay distinct");
        assert!(
            program.check().is_ok(),
            "merged program must check: {:?}",
            program.check()
        );
        let call_target = |caller_name: &str| -> String {
            let caller = program
                .functions
                .iter()
                .find(|function| function.name == caller_name)
                .unwrap_or_else(|| panic!("{caller_name} merged"));
            let Statement::Return { value } = &caller.body[0] else {
                panic!("expected return in {caller_name}");
            };
            match &value.kind {
                ExpressionKind::Call { function, .. } => function.clone(),
                other => panic!("expected call in {caller_name}, got {other:?}"),
            }
        };
        let helper_value = |name: &str| -> String {
            let helper = program
                .functions
                .iter()
                .find(|function| function.name == name)
                .unwrap_or_else(|| panic!("helper {name} merged"));
            match &helper.body[0] {
                Statement::Return { value } => match &value.kind {
                    ExpressionKind::Literal(Literal::Fixed { value, .. }) => value.clone(),
                    other => panic!("expected literal in helper {name}, got {other:?}"),
                },
                other => panic!("expected return in helper {name}, got {other:?}"),
            }
        };
        let first_target = call_target("from_first");
        let second_target = call_target("from_second");
        assert_ne!(first_target, second_target);
        assert_ne!(first_target, "helper");
        assert_ne!(second_target, "helper");
        assert!(first_target.starts_with("helper__"), "{first_target}");
        assert!(second_target.starts_with("helper__"), "{second_target}");
        assert_eq!(helper_value(&first_target), "1");
        assert_eq!(helper_value(&second_target), "2");
        assert_eq!(
            program.function_meta[&first_target].linkage,
            Linkage::Internal
        );
        assert_eq!(
            program.function_meta[&second_target].linkage,
            Linkage::Internal
        );
        compile_program(&program, &HashSet::new(), None, "split_functions")
            .expect("merged program compiles");
    }

    #[test]
    fn file_local_function_renames_update_addresses_and_closures() {
        let address_unit = |value: &str| {
            let mut program = Program {
                functions: vec![
                    Function {
                        name: "helper".into(),
                        parameters: Vec::new(),
                        return_type: I32,
                        body: vec![Statement::Return {
                            value: literal(value),
                        }],
                        span: Span::EMPTY,
                    },
                    Function {
                        name: "address_caller".into(),
                        parameters: Vec::new(),
                        return_type: ValueType::Pointer,
                        body: vec![Statement::Return {
                            value: Expression::new(
                                ExpressionKind::FunctionAddress {
                                    name: "helper".into(),
                                },
                                Span::EMPTY,
                            ),
                        }],
                        span: Span::EMPTY,
                    },
                ],
                ..Program::default()
            };
            program.function_meta.insert(
                "helper".into(),
                FunctionMeta {
                    linkage: Linkage::Internal,
                    ..FunctionMeta::default()
                },
            );
            program
        };
        let closure_unit = |value: &str| {
            let fn_type = ValueType::Aggregate(TypeId(0));
            let mut program = Program {
                types: vec![TypeDefinition::Function {
                    parameters: Vec::new(),
                    return_type: I32,
                    capture: CaptureKind::Immutable,
                    calling_convention: CallingConvention::Default,
                    variadic: false,
                }],
                functions: vec![
                    Function {
                        name: "helper".into(),
                        parameters: Vec::new(),
                        return_type: I32,
                        body: vec![Statement::Return {
                            value: literal(value),
                        }],
                        span: Span::EMPTY,
                    },
                    Function {
                        name: "closure_caller".into(),
                        parameters: Vec::new(),
                        return_type: I32,
                        body: vec![
                            Statement::Let {
                                name: "clos".into(),
                                value_type: Some(fn_type),
                                value: Expression::new(
                                    ExpressionKind::Closure {
                                        function: "helper".into(),
                                        value_type: fn_type,
                                        captures: Vec::new(),
                                    },
                                    Span::EMPTY,
                                ),
                                span: Span::EMPTY,
                            },
                            Statement::Return {
                                value: Expression::new(
                                    ExpressionKind::CallValue {
                                        callee: Box::new(Expression::new(
                                            ExpressionKind::Name("clos".into()),
                                            Span::EMPTY,
                                        )),
                                        arguments: Vec::new(),
                                    },
                                    Span::EMPTY,
                                ),
                            },
                        ],
                        span: Span::EMPTY,
                    },
                ],
                ..Program::default()
            };
            program.function_meta.insert(
                "helper".into(),
                FunctionMeta {
                    linkage: Linkage::Internal,
                    ..FunctionMeta::default()
                },
            );
            program
        };
        let (program, _, _) = merge_units(&[
            unit("address.syn", address_unit("1")),
            unit("closure.syn", closure_unit("2")),
        ])
        .expect("file-local functions of different units stay distinct");
        assert!(
            program.check().is_ok(),
            "merged program must check: {:?}",
            program.check()
        );
        let address_caller = program
            .functions
            .iter()
            .find(|function| function.name == "address_caller")
            .expect("address_caller merged");
        let Statement::Return { value } = &address_caller.body[0] else {
            panic!("expected return in address_caller");
        };
        let ExpressionKind::FunctionAddress {
            name: address_target,
        } = &value.kind
        else {
            panic!("expected function address, got {:?}", value.kind);
        };
        let closure_caller = program
            .functions
            .iter()
            .find(|function| function.name == "closure_caller")
            .expect("closure_caller merged");
        let Statement::Let { value, .. } = &closure_caller.body[0] else {
            panic!("expected closure binding");
        };
        let ExpressionKind::Closure { function, .. } = &value.kind else {
            panic!("expected closure, got {:?}", value.kind);
        };
        assert_ne!(address_target, "helper");
        assert_ne!(function, "helper");
        assert_ne!(address_target, function);
        assert!(address_target.starts_with("helper__"), "{address_target}");
        assert!(function.starts_with("helper__"), "{function}");
        assert!(program.functions.iter().any(|f| f.name == *address_target));
        assert!(program.functions.iter().any(|f| f.name == *function));
    }

    #[test]
    fn normalize_relative_rejects_absolute_and_escaping_paths() {
        assert_eq!(
            normalize_relative(Path::new("./src/../src/main.syn")).unwrap(),
            PathBuf::from("src/main.syn")
        );
        assert!(
            normalize_relative(Path::new("/src/main.syn"))
                .unwrap_err()
                .contains("absolute")
        );
        assert!(
            normalize_relative(Path::new("../escape.syn"))
                .unwrap_err()
                .contains("escapes")
        );
    }

    fn closure_shadow_program() -> Program {
        let fn_type = ValueType::Aggregate(TypeId(0));
        let mut program = Program {
            types: vec![TypeDefinition::Function {
                parameters: vec![I32],
                return_type: I32,
                capture: CaptureKind::Immutable,
                calling_convention: CallingConvention::Default,
                variadic: false,
            }],
            globals: vec![Global {
                name: "x".into(),
                value_type: I32,
                value: literal("100"),
                span: Span::EMPTY,
                constant: false,
            }],
            functions: vec![
                Function {
                    name: "add_x".into(),
                    parameters: vec![Parameter::new("y", I32, Span::EMPTY)],
                    return_type: I32,
                    body: vec![Statement::Return {
                        value: Expression::new(
                            ExpressionKind::Binary {
                                op: BinaryOp::Add,
                                left: Box::new(Expression::new(
                                    ExpressionKind::Name("x".into()),
                                    Span::EMPTY,
                                )),
                                right: Box::new(Expression::new(
                                    ExpressionKind::Name("y".into()),
                                    Span::EMPTY,
                                )),
                            },
                            Span::EMPTY,
                        ),
                    }],
                    span: Span::EMPTY,
                },
                Function {
                    name: "run".into(),
                    parameters: Vec::new(),
                    return_type: I32,
                    body: vec![
                        Statement::Let {
                            name: "x".into(),
                            value_type: Some(I32),
                            value: literal("15"),
                            span: Span::EMPTY,
                        },
                        Statement::Let {
                            name: "clos".into(),
                            value_type: Some(fn_type),
                            value: Expression::new(
                                ExpressionKind::Closure {
                                    function: "add_x".into(),
                                    value_type: fn_type,
                                    captures: vec![Capture {
                                        name: "x".into(),
                                        mode: CaptureMode::ByValue,
                                    }],
                                },
                                Span::EMPTY,
                            ),
                            span: Span::EMPTY,
                        },
                        Statement::Return {
                            value: Expression::new(
                                ExpressionKind::CallValue {
                                    callee: Box::new(Expression::new(
                                        ExpressionKind::Name("clos".into()),
                                        Span::EMPTY,
                                    )),
                                    arguments: vec![literal("5")],
                                },
                                Span::EMPTY,
                            ),
                        },
                    ],
                    span: Span::EMPTY,
                },
            ],
            ..Program::default()
        };
        program.global_meta.insert(
            "x".into(),
            GlobalMeta {
                linkage: Linkage::Internal,
                ..GlobalMeta::default()
            },
        );
        program
    }

    fn nested_closure_shadow_program() -> Program {
        let fn_type = ValueType::Aggregate(TypeId(0));
        let mut program = closure_shadow_program();
        program.functions[0].name = "inner".into();
        if let Statement::Let { value, .. } = &mut program.functions[1].body[1]
            && let ExpressionKind::Closure { function, .. } = &mut value.kind
        {
            *function = "outer".into();
        }
        let outer = Function {
            name: "outer".into(),
            parameters: vec![Parameter::new("z", I32, Span::EMPTY)],
            return_type: I32,
            body: vec![
                Statement::Let {
                    name: "inner_clos".into(),
                    value_type: Some(fn_type),
                    value: Expression::new(
                        ExpressionKind::Closure {
                            function: "inner".into(),
                            value_type: fn_type,
                            captures: vec![Capture {
                                name: "x".into(),
                                mode: CaptureMode::ByValue,
                            }],
                        },
                        Span::EMPTY,
                    ),
                    span: Span::EMPTY,
                },
                Statement::Return {
                    value: Expression::new(
                        ExpressionKind::CallValue {
                            callee: Box::new(Expression::new(
                                ExpressionKind::Name("inner_clos".into()),
                                Span::EMPTY,
                            )),
                            arguments: vec![Expression::new(
                                ExpressionKind::Name("z".into()),
                                Span::EMPTY,
                            )],
                        },
                        Span::EMPTY,
                    ),
                },
            ],
            span: Span::EMPTY,
        };
        program.functions.insert(1, outer);
        program
    }

    fn create_private_dir(path: &Path) -> std::io::Result<()> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            std::fs::DirBuilder::new().mode(0o700).create(path)
        }
        #[cfg(not(unix))]
        {
            std::fs::create_dir(path)
        }
    }

    fn run_rust(main_rs: &str, name: &str) -> i32 {
        run_rust_with(main_rs, name, None)
    }

    /// The subset of `wide`'s `u32x4` the generated vector comparisons use.
    const WIDE_STUB: &str = r#"
#[derive(Clone, Copy)]
pub struct u32x4([u32; 4]);

impl u32x4 {
    pub fn from(value: [u32; 4]) -> Self {
        Self(value)
    }

    pub fn to_array(self) -> [u32; 4] {
        self.0
    }

    fn lanes(self, other: Self, f: impl Fn(u32, u32) -> u32) -> Self {
        let mut out = [0u32; 4];
        let mut index = 0;
        while index < 4 {
            out[index] = f(self.0[index], other.0[index]);
            index += 1;
        }
        Self(out)
    }

    pub fn simd_eq(self, other: Self) -> Self {
        self.lanes(other, |a, b| if a == b { u32::MAX } else { 0 })
    }

    pub fn simd_ne(self, other: Self) -> Self {
        self.lanes(other, |a, b| if a != b { u32::MAX } else { 0 })
    }

    pub fn simd_lt(self, other: Self) -> Self {
        self.lanes(other, |a, b| if a < b { u32::MAX } else { 0 })
    }

    pub fn simd_le(self, other: Self) -> Self {
        self.lanes(other, |a, b| if a <= b { u32::MAX } else { 0 })
    }

    pub fn simd_gt(self, other: Self) -> Self {
        self.lanes(other, |a, b| if a > b { u32::MAX } else { 0 })
    }

    pub fn simd_ge(self, other: Self) -> Self {
        self.lanes(other, |a, b| if a >= b { u32::MAX } else { 0 })
    }
}
"#;

    fn run_rust_with_wide(main_rs: &str, name: &str) -> i32 {
        run_rust_with(main_rs, name, Some(WIDE_STUB))
    }

    fn run_rust_with(main_rs: &str, name: &str, wide: Option<&str>) -> i32 {
        let dir = std::env::temp_dir().join(format!(
            "uast-translate-closure-{name}-{}",
            std::process::id()
        ));
        create_private_dir(&dir).expect("create private temp directory");
        let mut extern_args: Vec<std::ffi::OsString> = Vec::new();
        if let Some(wide) = wide {
            let wide_source = dir.join("wide.rs");
            let wide_library = dir.join("libwide.rlib");
            std::fs::write(&wide_source, wide).unwrap();
            let output = match std::process::Command::new("rustc")
                .arg("--edition=2024")
                .arg("--crate-type=rlib")
                .arg("--crate-name=wide")
                .arg(&wide_source)
                .arg("-o")
                .arg(&wide_library)
                .output()
            {
                Ok(output) => output,
                Err(error) => {
                    std::fs::remove_dir_all(&dir).expect("remove temp directory");
                    panic!("invoke rustc for wide stub: {error}");
                }
            };
            if !output.status.success() {
                std::fs::remove_dir_all(&dir).expect("remove temp directory");
                panic!(
                    "rustc failed to build wide stub:\n{}",
                    String::from_utf8_lossy(&output.stderr)
                );
            }
            extern_args.push("--extern".into());
            extern_args.push(format!("wide={}", wide_library.display()).into());
        }
        let source = dir.join("main.rs");
        let binary = dir.join("prog");
        std::fs::write(&source, main_rs).unwrap();
        let output = match std::process::Command::new("rustc")
            .arg("--edition=2024")
            .arg(&source)
            .args(&extern_args)
            .arg("-o")
            .arg(&binary)
            .output()
        {
            Ok(output) => output,
            Err(error) => {
                std::fs::remove_dir_all(&dir).expect("remove temp directory");
                panic!("invoke rustc: {error}");
            }
        };
        if !output.status.success() {
            std::fs::remove_dir_all(&dir).expect("remove temp directory");
            panic!(
                "rustc failed:\n{}\n--- generated Rust ---\n{}",
                String::from_utf8_lossy(&output.stderr),
                main_rs
            );
        }
        let status = match std::process::Command::new(&binary).status() {
            Ok(status) => status,
            Err(error) => {
                std::fs::remove_dir_all(&dir).expect("remove temp directory");
                panic!("run compiled binary: {error}");
            }
        };
        std::fs::remove_dir_all(&dir).expect("remove temp directory");
        status.code().unwrap_or(-1)
    }

    #[test]
    fn file_local_global_rename_keeps_closure_capture_shadowing() {
        let program = closure_shadow_program();
        let (merged, _, _) = merge_units(&[unit("closures.syn", program)]).expect("merge succeeds");
        assert_ne!(merged.globals[0].name, "x");

        let add_x = merged
            .functions
            .iter()
            .find(|function| function.name == "add_x")
            .expect("add_x merged");
        let Statement::Return { value } = &add_x.body[0] else {
            panic!("expected return");
        };
        let ExpressionKind::Binary { left, .. } = &value.kind else {
            panic!("expected binary");
        };
        assert!(
            matches!(&left.kind, ExpressionKind::Name(name) if name == "x"),
            "closure target must keep the captured local name x"
        );

        let run = merged
            .functions
            .iter()
            .find(|function| function.name == "run")
            .expect("run merged");
        let Statement::Let { value, .. } = &run.body[1] else {
            panic!("expected closure binding");
        };
        let ExpressionKind::Closure { captures, .. } = &value.kind else {
            panic!("expected closure");
        };
        assert_eq!(captures[0].name, "x");

        let tree = compile_program(&merged, &HashSet::new(), Some("run"), "closure_shadow")
            .expect("merged program compiles");
        let files = render_crate(&tree).expect("merged program renders");
        let main_rs = files
            .iter()
            .find(|(path, _)| path == "src/main.rs")
            .map(|(_, contents)| contents.clone())
            .expect("src/main.rs emitted");
        assert_eq!(
            run_rust(&main_rs, "shadow"),
            20,
            "captured x = 15 plus y = 5 must be 20, not global x = 100 plus y = 5\n{main_rs}"
        );
    }

    fn call_value(callee: &str, argument: Expression) -> Expression {
        Expression::new(
            ExpressionKind::CallValue {
                callee: Box::new(Expression::new(
                    ExpressionKind::Name(callee.into()),
                    Span::EMPTY,
                )),
                arguments: vec![argument],
            },
            Span::EMPTY,
        )
    }

    fn call_no_args(callee: &str) -> Expression {
        Expression::new(
            ExpressionKind::CallValue {
                callee: Box::new(Expression::new(
                    ExpressionKind::Name(callee.into()),
                    Span::EMPTY,
                )),
                arguments: Vec::new(),
            },
            Span::EMPTY,
        )
    }

    fn written_capture_program() -> Program {
        let fn_type = ValueType::Aggregate(TypeId(0));
        let mut program = Program {
            types: vec![TypeDefinition::Function {
                parameters: vec![I32],
                return_type: I32,
                capture: CaptureKind::Mutable,
                calling_convention: CallingConvention::Default,
                variadic: false,
            }],
            globals: vec![Global {
                name: "x".into(),
                value_type: I32,
                value: literal("100"),
                span: Span::EMPTY,
                constant: false,
            }],
            functions: vec![
                Function {
                    name: "bump_x".into(),
                    parameters: vec![Parameter::new("y", I32, Span::EMPTY)],
                    return_type: I32,
                    body: vec![
                        Statement::Assign {
                            name: "x".into(),
                            value: Expression::new(
                                ExpressionKind::Binary {
                                    op: BinaryOp::Add,
                                    left: Box::new(Expression::new(
                                        ExpressionKind::Name("x".into()),
                                        Span::EMPTY,
                                    )),
                                    right: Box::new(Expression::new(
                                        ExpressionKind::Name("y".into()),
                                        Span::EMPTY,
                                    )),
                                },
                                Span::EMPTY,
                            ),
                            span: Span::EMPTY,
                        },
                        Statement::Return {
                            value: Expression::new(ExpressionKind::Name("x".into()), Span::EMPTY),
                        },
                    ],
                    span: Span::EMPTY,
                },
                Function {
                    name: "run".into(),
                    parameters: Vec::new(),
                    return_type: I32,
                    body: vec![
                        Statement::Let {
                            name: "x".into(),
                            value_type: Some(I32),
                            value: literal("0"),
                            span: Span::EMPTY,
                        },
                        Statement::Let {
                            name: "clos".into(),
                            value_type: Some(fn_type),
                            value: Expression::new(
                                ExpressionKind::Closure {
                                    function: "bump_x".into(),
                                    value_type: fn_type,
                                    captures: vec![Capture {
                                        name: "x".into(),
                                        mode: CaptureMode::ByValue,
                                    }],
                                },
                                Span::EMPTY,
                            ),
                            span: Span::EMPTY,
                        },
                        Statement::Let {
                            name: "first".into(),
                            value_type: Some(I32),
                            value: call_value("clos", literal("5")),
                            span: Span::EMPTY,
                        },
                        Statement::Return {
                            value: call_value("clos", literal("3")),
                        },
                    ],
                    span: Span::EMPTY,
                },
            ],
            ..Program::default()
        };
        program.global_meta.insert(
            "x".into(),
            GlobalMeta {
                linkage: Linkage::Internal,
                ..GlobalMeta::default()
            },
        );
        program
    }

    fn mutable_counter_capture_program() -> Program {
        let fn_type = ValueType::Aggregate(TypeId(0));
        let mut program = Program {
            types: vec![TypeDefinition::Function {
                parameters: Vec::new(),
                return_type: I32,
                capture: CaptureKind::Mutable,
                calling_convention: CallingConvention::Default,
                variadic: false,
            }],
            globals: vec![
                Global {
                    name: "x".into(),
                    value_type: I32,
                    value: literal("100"),
                    span: Span::EMPTY,
                    constant: false,
                },
                Global {
                    name: "count".into(),
                    value_type: I32,
                    value: literal("0"),
                    span: Span::EMPTY,
                    constant: false,
                },
            ],
            functions: vec![
                Function {
                    name: "bump".into(),
                    parameters: Vec::new(),
                    return_type: I32,
                    body: vec![
                        Statement::Assign {
                            name: "count".into(),
                            value: Expression::new(
                                ExpressionKind::Binary {
                                    op: BinaryOp::Add,
                                    left: Box::new(named("count")),
                                    right: Box::new(literal("1")),
                                },
                                Span::EMPTY,
                            ),
                            span: Span::EMPTY,
                        },
                        Statement::Return {
                            value: named("count"),
                        },
                    ],
                    span: Span::EMPTY,
                },
                Function {
                    name: "run".into(),
                    parameters: Vec::new(),
                    return_type: I32,
                    body: vec![
                        Statement::Let {
                            name: "x".into(),
                            value_type: Some(I32),
                            value: literal("15"),
                            span: Span::EMPTY,
                        },
                        Statement::Let {
                            name: "count".into(),
                            value_type: Some(I32),
                            value: literal("0"),
                            span: Span::EMPTY,
                        },
                        Statement::Let {
                            name: "clos".into(),
                            value_type: Some(fn_type),
                            value: Expression::new(
                                ExpressionKind::Closure {
                                    function: "bump".into(),
                                    value_type: fn_type,
                                    captures: vec![
                                        Capture {
                                            name: "x".into(),
                                            mode: CaptureMode::ByValue,
                                        },
                                        Capture {
                                            name: "count".into(),
                                            mode: CaptureMode::ByValue,
                                        },
                                    ],
                                },
                                Span::EMPTY,
                            ),
                            span: Span::EMPTY,
                        },
                        Statement::Let {
                            name: "first".into(),
                            value_type: Some(I32),
                            value: call_no_args("clos"),
                            span: Span::EMPTY,
                        },
                        Statement::Let {
                            name: "second".into(),
                            value_type: Some(I32),
                            value: call_no_args("clos"),
                            span: Span::EMPTY,
                        },
                        Statement::Return {
                            value: Expression::new(
                                ExpressionKind::Binary {
                                    op: BinaryOp::Add,
                                    left: Box::new(Expression::new(
                                        ExpressionKind::Binary {
                                            op: BinaryOp::Multiply,
                                            left: Box::new(named("first")),
                                            right: Box::new(literal("10")),
                                        },
                                        Span::EMPTY,
                                    )),
                                    right: Box::new(named("second")),
                                },
                                Span::EMPTY,
                            ),
                        },
                    ],
                    span: Span::EMPTY,
                },
            ],
            ..Program::default()
        };
        for global in ["x", "count"] {
            program.global_meta.insert(
                global.into(),
                GlobalMeta {
                    linkage: Linkage::Internal,
                    ..GlobalMeta::default()
                },
            );
        }
        program
    }

    const U32X4: ValueType = ValueType::Vector {
        lanes: 4,
        bits: 32,
        signedness: Signedness::Unsigned,
    };

    fn named(name: &str) -> Expression {
        Expression::new(ExpressionKind::Name(name.into()), Span::EMPTY)
    }

    fn vector_zero() -> Expression {
        Expression::new(ExpressionKind::Zero(U32X4), Span::EMPTY)
    }

    fn call_result(function: &str) -> Expression {
        Expression::new(
            ExpressionKind::Call {
                function: function.into(),
                arguments: Vec::new(),
            },
            Span::EMPTY,
        )
    }

    fn string_capture_program() -> Program {
        let fn_type = ValueType::Aggregate(TypeId(0));
        let string_literal = |text: &str| {
            Expression::new(
                ExpressionKind::Literal(Literal::String(text.into())),
                Span::EMPTY,
            )
        };
        let mut program = Program {
            types: vec![TypeDefinition::Function {
                parameters: vec![ValueType::String],
                return_type: ValueType::Boolean,
                capture: CaptureKind::Immutable,
                calling_convention: CallingConvention::Default,
                variadic: false,
            }],
            globals: vec![Global {
                name: "text".into(),
                value_type: ValueType::String,
                value: string_literal("global"),
                span: Span::EMPTY,
                constant: false,
            }],
            functions: vec![
                Function {
                    name: "make_text".into(),
                    parameters: Vec::new(),
                    return_type: ValueType::String,
                    body: vec![Statement::Return {
                        value: string_literal("local"),
                    }],
                    span: Span::EMPTY,
                },
                Function {
                    name: "compare_text".into(),
                    parameters: vec![Parameter::new("other", ValueType::String, Span::EMPTY)],
                    return_type: ValueType::Boolean,
                    body: vec![Statement::Return {
                        value: Expression::new(
                            ExpressionKind::Binary {
                                op: BinaryOp::Equal,
                                left: Box::new(named("text")),
                                right: Box::new(named("other")),
                            },
                            Span::EMPTY,
                        ),
                    }],
                    span: Span::EMPTY,
                },
                Function {
                    name: "run".into(),
                    parameters: Vec::new(),
                    return_type: I32,
                    body: vec![
                        Statement::Let {
                            name: "text".into(),
                            value_type: None,
                            value: call_result("make_text"),
                            span: Span::EMPTY,
                        },
                        Statement::Let {
                            name: "clos".into(),
                            value_type: Some(fn_type),
                            value: Expression::new(
                                ExpressionKind::Closure {
                                    function: "compare_text".into(),
                                    value_type: fn_type,
                                    captures: vec![Capture {
                                        name: "text".into(),
                                        mode: CaptureMode::ByValue,
                                    }],
                                },
                                Span::EMPTY,
                            ),
                            span: Span::EMPTY,
                        },
                        Statement::Let {
                            name: "same".into(),
                            value_type: Some(ValueType::Boolean),
                            value: call_value("clos", string_literal("local")),
                            span: Span::EMPTY,
                        },
                        Statement::Let {
                            name: "different".into(),
                            value_type: Some(ValueType::Boolean),
                            value: call_value("clos", string_literal("other")),
                            span: Span::EMPTY,
                        },
                        Statement::If {
                            condition: Expression::new(
                                ExpressionKind::Binary {
                                    op: BinaryOp::And,
                                    left: Box::new(named("same")),
                                    right: Box::new(Expression::new(
                                        ExpressionKind::Unary {
                                            op: UnaryOp::Not,
                                            operand: Box::new(named("different")),
                                        },
                                        Span::EMPTY,
                                    )),
                                },
                                Span::EMPTY,
                            ),
                            then_body: vec![Statement::Return {
                                value: literal("0"),
                            }],
                            else_body: vec![Statement::Return {
                                value: literal("1"),
                            }],
                        },
                    ],
                    span: Span::EMPTY,
                },
            ],
            ..Program::default()
        };
        program.global_meta.insert(
            "text".into(),
            GlobalMeta {
                linkage: Linkage::Internal,
                init_order: GlobalInit::Runtime { priority: 0 },
                ..GlobalMeta::default()
            },
        );
        program
    }

    #[test]
    fn file_local_global_rename_skips_owned_string_capture() {
        let program = string_capture_program();
        let (merged, _, _) = merge_units(&[unit("strings.syn", program)]).expect("merge succeeds");
        let compare = merged
            .functions
            .iter()
            .find(|function| function.name == "compare_text")
            .expect("compare_text merged");
        assert_eq!(
            compare.parameters.len(),
            1,
            "a reusable closure must not lift an owned String capture as a by-value parameter"
        );
        assert_eq!(compare.parameters[0].value_type, ValueType::String);
        assert!(
            merged.check().is_ok(),
            "merged program must check: {:?}",
            merged.check()
        );
        let main_rs = rendered_main(&merged, "run", "string_capture");
        assert_eq!(
            run_rust(&main_rs, "string-capture"),
            0,
            "the closure must stay callable more than once with its captured String\n{main_rs}"
        );
    }

    fn single_use_string_capture_program() -> Program {
        let fn_type = ValueType::Aggregate(TypeId(0));
        let string_literal = |text: &str| {
            Expression::new(
                ExpressionKind::Literal(Literal::String(text.into())),
                Span::EMPTY,
            )
        };
        let mut program = Program {
            types: vec![TypeDefinition::Function {
                parameters: vec![ValueType::String],
                return_type: ValueType::Boolean,
                capture: CaptureKind::Once,
                calling_convention: CallingConvention::Default,
                variadic: false,
            }],
            globals: vec![Global {
                name: "text".into(),
                value_type: ValueType::String,
                value: string_literal("global"),
                span: Span::EMPTY,
                constant: false,
            }],
            functions: vec![
                Function {
                    name: "make_text".into(),
                    parameters: Vec::new(),
                    return_type: ValueType::String,
                    body: vec![Statement::Return {
                        value: string_literal("local"),
                    }],
                    span: Span::EMPTY,
                },
                Function {
                    name: "compare_text".into(),
                    parameters: vec![Parameter::new("other", ValueType::String, Span::EMPTY)],
                    return_type: ValueType::Boolean,
                    body: vec![Statement::Return {
                        value: Expression::new(
                            ExpressionKind::Binary {
                                op: BinaryOp::Equal,
                                left: Box::new(named("text")),
                                right: Box::new(named("other")),
                            },
                            Span::EMPTY,
                        ),
                    }],
                    span: Span::EMPTY,
                },
                Function {
                    name: "run".into(),
                    parameters: Vec::new(),
                    return_type: I32,
                    body: vec![
                        Statement::Let {
                            name: "text".into(),
                            value_type: None,
                            value: call_result("make_text"),
                            span: Span::EMPTY,
                        },
                        Statement::Let {
                            name: "clos".into(),
                            value_type: Some(fn_type),
                            value: Expression::new(
                                ExpressionKind::Closure {
                                    function: "compare_text".into(),
                                    value_type: fn_type,
                                    captures: vec![Capture {
                                        name: "text".into(),
                                        mode: CaptureMode::ByValue,
                                    }],
                                },
                                Span::EMPTY,
                            ),
                            span: Span::EMPTY,
                        },
                        Statement::If {
                            condition: call_value("clos", string_literal("local")),
                            then_body: vec![Statement::Return {
                                value: literal("0"),
                            }],
                            else_body: vec![Statement::Return {
                                value: literal("1"),
                            }],
                        },
                    ],
                    span: Span::EMPTY,
                },
            ],
            ..Program::default()
        };
        program.global_meta.insert(
            "text".into(),
            GlobalMeta {
                linkage: Linkage::Internal,
                init_order: GlobalInit::Runtime { priority: 0 },
                ..GlobalMeta::default()
            },
        );
        program
    }

    fn other_text_unit_program() -> Program {
        let string_literal = |text: &str| {
            Expression::new(
                ExpressionKind::Literal(Literal::String(text.into())),
                Span::EMPTY,
            )
        };
        let mut program = Program {
            globals: vec![Global {
                name: "text".into(),
                value_type: ValueType::String,
                value: string_literal("other"),
                span: Span::EMPTY,
                constant: false,
            }],
            functions: vec![Function {
                name: "other_text".into(),
                parameters: Vec::new(),
                return_type: ValueType::String,
                body: vec![Statement::Return {
                    value: named("text"),
                }],
                span: Span::EMPTY,
            }],
            ..Program::default()
        };
        program.global_meta.insert(
            "text".into(),
            GlobalMeta {
                linkage: Linkage::Internal,
                init_order: GlobalInit::Runtime { priority: 0 },
                ..GlobalMeta::default()
            },
        );
        program
    }

    #[test]
    fn file_local_global_rename_lifts_single_use_string_capture_across_units() {
        let (merged, _, _) = merge_units(&[
            unit("first.syn", single_use_string_capture_program()),
            unit("second.syn", other_text_unit_program()),
        ])
        .expect("a single-use closure may move its owned String capture");
        assert!(
            merged.globals.iter().all(|global| global.name != "text"),
            "both file-local text globals must be unit-qualified"
        );
        let compare = merged
            .functions
            .iter()
            .find(|function| function.name == "compare_text")
            .expect("compare_text merged");
        assert_eq!(
            compare
                .parameters
                .iter()
                .map(|parameter| parameter.name.as_str())
                .collect::<Vec<_>>(),
            ["text", "other"],
            "the single-use closure must take its captured String as a leading parameter"
        );
        assert_eq!(compare.parameters[0].value_type, ValueType::String);
        assert!(
            merged.check().is_ok(),
            "merged program must check: {:?}",
            merged.check()
        );
        let main_rs = rendered_main(&merged, "run", "single_use_string_capture");
        assert_eq!(
            run_rust(&main_rs, "single-use-string-capture"),
            0,
            "the single-use closure must read its captured local String\n{main_rs}"
        );
    }

    fn array_capture_program() -> Program {
        let fn_type = ValueType::Aggregate(TypeId(0));
        let array_type = ValueType::Aggregate(TypeId(1));
        let mut program = Program {
            types: vec![
                TypeDefinition::Function {
                    parameters: Vec::new(),
                    return_type: I32,
                    capture: CaptureKind::Immutable,
                    calling_convention: CallingConvention::Default,
                    variadic: false,
                },
                TypeDefinition::Array {
                    element: I32,
                    length: 2,
                },
            ],
            globals: vec![Global {
                name: "samples".into(),
                value_type: I32,
                value: literal("7"),
                span: Span::EMPTY,
                constant: false,
            }],
            functions: vec![
                Function {
                    name: "first_sample".into(),
                    parameters: Vec::new(),
                    return_type: I32,
                    body: vec![Statement::Return {
                        value: Expression::new(
                            ExpressionKind::Index {
                                value: Box::new(named("samples")),
                                index: Box::new(literal("0")),
                            },
                            Span::EMPTY,
                        ),
                    }],
                    span: Span::EMPTY,
                },
                Function {
                    name: "run".into(),
                    parameters: Vec::new(),
                    return_type: I32,
                    body: vec![
                        Statement::Let {
                            name: "samples".into(),
                            value_type: Some(array_type),
                            value: Expression::new(
                                ExpressionKind::Array {
                                    value_type: array_type,
                                    elements: vec![(0, literal("3")), (1, literal("4"))],
                                },
                                Span::EMPTY,
                            ),
                            span: Span::EMPTY,
                        },
                        Statement::Let {
                            name: "clos".into(),
                            value_type: Some(fn_type),
                            value: Expression::new(
                                ExpressionKind::Closure {
                                    function: "first_sample".into(),
                                    value_type: fn_type,
                                    captures: vec![Capture {
                                        name: "samples".into(),
                                        mode: CaptureMode::ByValue,
                                    }],
                                },
                                Span::EMPTY,
                            ),
                            span: Span::EMPTY,
                        },
                        Statement::Return {
                            value: Expression::new(
                                ExpressionKind::CallValue {
                                    callee: Box::new(named("clos")),
                                    arguments: Vec::new(),
                                },
                                Span::EMPTY,
                            ),
                        },
                    ],
                    span: Span::EMPTY,
                },
            ],
            ..Program::default()
        };
        program.global_meta.insert(
            "samples".into(),
            GlobalMeta {
                linkage: Linkage::Internal,
                ..GlobalMeta::default()
            },
        );
        program
    }

    #[test]
    fn file_local_global_rename_lifts_copyable_array_capture() {
        let program = array_capture_program();
        let (merged, _, _) = merge_units(&[unit("arrays.syn", program)]).expect("merge succeeds");
        assert_ne!(merged.globals[0].name, "samples");
        let first_sample = merged
            .functions
            .iter()
            .find(|function| function.name == "first_sample")
            .expect("first_sample merged");
        assert_eq!(first_sample.parameters.len(), 1);
        assert_eq!(first_sample.parameters[0].name, "samples");
        assert_eq!(
            first_sample.parameters[0].value_type,
            ValueType::Aggregate(TypeId(1))
        );
        assert!(
            merged.check().is_ok(),
            "merged program must check: {:?}",
            merged.check()
        );
        let main_rs = rendered_main(&merged, "run", "array_capture");
        assert!(
            main_rs.contains("fn first_sample ( mut samples : [ i32 ;"),
            "the kernel must take an [i32; 2] capture:\n{main_rs}"
        );
        assert_eq!(
            run_rust(&main_rs, "array-capture"),
            3,
            "the closure must read its captured [3, 4] rather than global samples = 7\n{main_rs}"
        );
    }

    fn global_array_capture_program() -> Program {
        let array_type = ValueType::Aggregate(TypeId(1));
        let mut program = array_capture_program();
        program.globals[0].value_type = array_type;
        program.globals[0].value = Expression::new(
            ExpressionKind::Array {
                value_type: array_type,
                elements: vec![(0, literal("7")), (1, literal("8"))],
            },
            Span::EMPTY,
        );
        program
    }

    #[test]
    fn exported_closure_target_keeps_declared_signature() {
        let exported: HashSet<String> = ["first_sample".to_string()].into_iter().collect();
        let (merged, exports, entry) =
            merge_units(&[
                unit("arrays.syn", global_array_capture_program()).with_exported(exported)
            ])
            .expect("a protected export must not block merging");
        assert!(entry.is_none());
        assert!(exports.contains("first_sample"));
        let first_sample = merged
            .functions
            .iter()
            .find(|function| function.name == "first_sample")
            .expect("first_sample merged");
        assert_eq!(
            first_sample.parameters.len(),
            0,
            "an exported closure target must keep its declared empty parameter list"
        );
        assert!(
            merged.check().is_ok(),
            "merged program must check: {:?}",
            merged.check()
        );
        let tree = compile_program(&merged, &exports, None, "array_export")
            .expect("exported program compiles");
        let files = render_crate(&tree).expect("exported program renders");
        let lib_rs = files
            .iter()
            .find(|(path, _)| path == "src/lib.rs")
            .map(|(_, contents)| contents)
            .expect("src/lib.rs emitted");
        assert!(
            lib_rs.contains("pub fn first_sample ( ) -> i32"),
            "the export must keep a zero-argument signature:\n{lib_rs}"
        );
    }

    #[test]
    fn entry_closure_target_keeps_zero_argument_entry_call() {
        let (merged, _, entry) = merge_units(&[
            unit("arrays.syn", global_array_capture_program()).with_entry("first_sample")
        ])
        .expect("a protected entry must not block merging");
        assert_eq!(entry.as_deref(), Some("first_sample"));
        let first_sample = merged
            .functions
            .iter()
            .find(|function| function.name == "first_sample")
            .expect("first_sample merged");
        assert_eq!(
            first_sample.parameters.len(),
            0,
            "an entry closure target must keep its declared empty parameter list"
        );
        assert!(
            merged.check().is_ok(),
            "merged program must check: {:?}",
            merged.check()
        );
        let main_rs = rendered_main(&merged, "first_sample", "array_entry");
        assert!(
            main_rs.contains("first_sample ( )"),
            "the entry call must pass no capture argument:\n{main_rs}"
        );
        assert_eq!(
            run_rust(&main_rs, "array-entry"),
            7,
            "the entry must read the global samples = 7 with no capture supplied\n{main_rs}"
        );
    }

    fn already_lifted_exported_capture_program(target: &str, runner: &str) -> Program {
        let fn_type = ValueType::Aggregate(TypeId(0));
        let mut program = Program {
            types: vec![TypeDefinition::Function {
                parameters: Vec::new(),
                return_type: I32,
                capture: CaptureKind::Immutable,
                calling_convention: CallingConvention::Default,
                variadic: false,
            }],
            globals: vec![Global {
                name: "x".into(),
                value_type: I32,
                value: literal("100"),
                span: Span::EMPTY,
                constant: false,
            }],
            functions: vec![
                Function {
                    name: target.into(),
                    parameters: vec![Parameter::new("x", I32, Span::EMPTY)],
                    return_type: I32,
                    body: vec![Statement::Return { value: named("x") }],
                    span: Span::EMPTY,
                },
                Function {
                    name: runner.into(),
                    parameters: Vec::new(),
                    return_type: I32,
                    body: vec![
                        Statement::Let {
                            name: "x".into(),
                            value_type: Some(I32),
                            value: literal("15"),
                            span: Span::EMPTY,
                        },
                        Statement::Let {
                            name: "clos".into(),
                            value_type: Some(fn_type),
                            value: Expression::new(
                                ExpressionKind::Closure {
                                    function: target.into(),
                                    value_type: fn_type,
                                    captures: vec![Capture {
                                        name: "x".into(),
                                        mode: CaptureMode::ByValue,
                                    }],
                                },
                                Span::EMPTY,
                            ),
                            span: Span::EMPTY,
                        },
                        Statement::Return {
                            value: Expression::new(
                                ExpressionKind::CallValue {
                                    callee: Box::new(named("clos")),
                                    arguments: Vec::new(),
                                },
                                Span::EMPTY,
                            ),
                        },
                    ],
                    span: Span::EMPTY,
                },
            ],
            ..Program::default()
        };
        program.claims.exported.insert(target.into());
        program.global_meta.insert(
            "x".into(),
            GlobalMeta {
                linkage: Linkage::Internal,
                ..GlobalMeta::default()
            },
        );
        program
    }

    #[test]
    fn merge_units_isolates_globals_behind_already_lifted_exported_targets() {
        let first_exported: HashSet<String> = ["keep_first".to_string()].into_iter().collect();
        let second_exported: HashSet<String> = ["keep_second".to_string()].into_iter().collect();
        let (merged, _, _) = merge_units(&[
            unit(
                "first.syn",
                already_lifted_exported_capture_program("keep_first", "first_run"),
            )
            .with_exported(first_exported),
            unit(
                "second.syn",
                already_lifted_exported_capture_program("keep_second", "second_run"),
            )
            .with_exported(second_exported),
        ])
        .expect("already-lifted exported closure targets must not block merging");
        let names: Vec<&str> = merged
            .globals
            .iter()
            .map(|global| global.name.as_str())
            .collect();
        assert_eq!(names.len(), 2);
        assert_ne!(names[0], names[1]);
        assert_ne!(names[0], "x");
        assert_ne!(names[1], "x");
        assert!(
            names.iter().all(|name| name.starts_with("x__")),
            "both file-local globals must be unit-qualified: {names:?}"
        );
        for target in ["keep_first", "keep_second"] {
            let function = merged
                .functions
                .iter()
                .find(|function| function.name == target)
                .unwrap_or_else(|| panic!("{target} merged"));
            assert_eq!(
                function.parameters.len(),
                1,
                "an already-lifted exported target must keep its signature"
            );
            assert_eq!(function.parameters[0].name, "x");
        }
        assert!(
            merged.check().is_ok(),
            "merged program must check: {:?}",
            merged.check()
        );
    }

    fn finalizer_capture_program() -> Program {
        let fn_type = ValueType::Aggregate(TypeId(0));
        let tag = ValueType::Aggregate(TypeId(1));
        let writing = ValueType::Reference(TypeId(2));
        let stored = ValueType::Aggregate(TypeId(3));
        let record = |value_type: ValueType, fields: Vec<(&str, Expression)>| {
            Expression::new(
                ExpressionKind::Record {
                    value_type,
                    fields: fields
                        .into_iter()
                        .map(|(field, value)| (field.to_string(), value))
                        .collect(),
                },
                Span::EMPTY,
            )
        };
        let reached = |root: &str, field: &str| {
            Expression::new(
                ExpressionKind::Field {
                    value: Box::new(Expression::new(
                        ExpressionKind::Target {
                            reference: Box::new(named(root)),
                        },
                        Span::EMPTY,
                    )),
                    field: field.into(),
                },
                Span::EMPTY,
            )
        };
        let field = |root: &str, field: &str| {
            Expression::new(
                ExpressionKind::Field {
                    value: Box::new(named(root)),
                    field: field.into(),
                },
                Span::EMPTY,
            )
        };
        let bind = |name: &str, value_type: Option<ValueType>, value: Expression| Statement::Let {
            name: name.into(),
            value_type,
            value,
            span: Span::EMPTY,
        };
        let mut program = Program {
            types: vec![
                TypeDefinition::Function {
                    parameters: Vec::new(),
                    return_type: I32,
                    capture: CaptureKind::Once,
                    calling_convention: CallingConvention::Default,
                    variadic: false,
                },
                TypeDefinition::Record {
                    name: "tag".into(),
                    fields: vec![Field {
                        name: "id".into(),
                        value_type: I32,
                    }],
                    overlapping: false,
                    span: Span::EMPTY,
                },
                TypeDefinition::Access {
                    target: tag,
                    hold: Hold::Borrowed { mutable: true },
                    nullable: false,
                },
                TypeDefinition::Record {
                    name: "stored".into(),
                    fields: vec![Field {
                        name: "id".into(),
                        value_type: I32,
                    }],
                    overlapping: false,
                    span: Span::EMPTY,
                },
            ],
            globals: vec![
                Global {
                    name: "log".into(),
                    value_type: I32,
                    value: literal("0"),
                    span: Span::EMPTY,
                    constant: false,
                },
                Global {
                    name: "first".into(),
                    value_type: stored,
                    value: record(stored, vec![("id", literal("100"))]),
                    span: Span::EMPTY,
                    constant: false,
                },
                Global {
                    name: "second".into(),
                    value_type: stored,
                    value: record(stored, vec![("id", literal("200"))]),
                    span: Span::EMPTY,
                    constant: false,
                },
            ],
            members: vec![uast_semantic::Member {
                of: TypeId(1),
                name: "end".into(),
                function: "tag_end".into(),
                role: uast_semantic::MemberRole::Finalizer,
            }],
            functions: vec![
                Function {
                    name: "tag_new".into(),
                    parameters: vec![Parameter::new("id", I32, Span::EMPTY)],
                    return_type: tag,
                    body: vec![Statement::Return {
                        value: record(tag, vec![("id", named("id"))]),
                    }],
                    span: Span::EMPTY,
                },
                Function {
                    name: "tag_end".into(),
                    parameters: vec![Parameter::new("t", writing, Span::EMPTY)],
                    return_type: ValueType::Unit,
                    body: vec![Statement::Assign {
                        name: "log".into(),
                        value: Expression::new(
                            ExpressionKind::Binary {
                                op: BinaryOp::Add,
                                left: Box::new(Expression::new(
                                    ExpressionKind::Binary {
                                        op: BinaryOp::Multiply,
                                        left: Box::new(named("log")),
                                        right: Box::new(literal("10")),
                                    },
                                    Span::EMPTY,
                                )),
                                right: Box::new(reached("t", "id")),
                            },
                            Span::EMPTY,
                        ),
                        span: Span::EMPTY,
                    }],
                    span: Span::EMPTY,
                },
                Function {
                    name: "total".into(),
                    parameters: Vec::new(),
                    return_type: I32,
                    body: vec![Statement::Return {
                        value: Expression::new(
                            ExpressionKind::Binary {
                                op: BinaryOp::Add,
                                left: Box::new(field("first", "id")),
                                right: Box::new(field("second", "id")),
                            },
                            Span::EMPTY,
                        ),
                    }],
                    span: Span::EMPTY,
                },
                Function {
                    name: "body".into(),
                    parameters: Vec::new(),
                    return_type: ValueType::Unit,
                    body: vec![
                        bind(
                            "second",
                            Some(tag),
                            Expression::new(
                                ExpressionKind::Call {
                                    function: "tag_new".into(),
                                    arguments: vec![literal("2")],
                                },
                                Span::EMPTY,
                            ),
                        ),
                        bind(
                            "first",
                            Some(tag),
                            Expression::new(
                                ExpressionKind::Call {
                                    function: "tag_new".into(),
                                    arguments: vec![literal("1")],
                                },
                                Span::EMPTY,
                            ),
                        ),
                        bind(
                            "clos",
                            Some(fn_type),
                            Expression::new(
                                ExpressionKind::Closure {
                                    function: "total".into(),
                                    value_type: fn_type,
                                    captures: vec![
                                        Capture {
                                            name: "first".into(),
                                            mode: CaptureMode::ByValue,
                                        },
                                        Capture {
                                            name: "second".into(),
                                            mode: CaptureMode::ByValue,
                                        },
                                    ],
                                },
                                Span::EMPTY,
                            ),
                        ),
                        Statement::Evaluate {
                            value: Expression::new(
                                ExpressionKind::CallValue {
                                    callee: Box::new(named("clos")),
                                    arguments: Vec::new(),
                                },
                                Span::EMPTY,
                            ),
                        },
                    ],
                    span: Span::EMPTY,
                },
                Function {
                    name: "run".into(),
                    parameters: Vec::new(),
                    return_type: I32,
                    body: vec![
                        Statement::Evaluate {
                            value: call_result("body"),
                        },
                        Statement::Return {
                            value: named("log"),
                        },
                    ],
                    span: Span::EMPTY,
                },
            ],
            ..Program::default()
        };
        program.global_meta.insert(
            "first".into(),
            GlobalMeta {
                linkage: Linkage::Internal,
                ..GlobalMeta::default()
            },
        );
        program
    }

    #[test]
    fn file_local_global_rename_keeps_finalizer_capture_order() {
        let (merged, _, _) = merge_units(&[unit("finalizers.syn", finalizer_capture_program())])
            .expect("merge succeeds");
        let total = merged
            .functions
            .iter()
            .find(|function| function.name == "total")
            .expect("total merged");
        assert_eq!(
            total.parameters.len(),
            0,
            "captures whose finalizers record their order must not be lifted"
        );
        assert!(
            merged.check().is_ok(),
            "merged program must check: {:?}",
            merged.check()
        );
        let main_rs = rendered_main(&merged, "run", "finalizer_capture");
        assert_eq!(
            run_rust(&main_rs, "finalizer-capture"),
            12,
            "the closure must drop its captured owners in capture-list order\n{main_rs}"
        );
    }

    fn unread_finalizer_capture_program() -> Program {
        let fn_type = ValueType::Aggregate(TypeId(0));
        let tag = ValueType::Aggregate(TypeId(1));
        let writing = ValueType::Reference(TypeId(2));
        let stored = ValueType::Aggregate(TypeId(3));
        let record = |value_type: ValueType, fields: Vec<(&str, Expression)>| {
            Expression::new(
                ExpressionKind::Record {
                    value_type,
                    fields: fields
                        .into_iter()
                        .map(|(field, value)| (field.to_string(), value))
                        .collect(),
                },
                Span::EMPTY,
            )
        };
        let reached = |root: &str, field: &str| {
            Expression::new(
                ExpressionKind::Field {
                    value: Box::new(Expression::new(
                        ExpressionKind::Target {
                            reference: Box::new(named(root)),
                        },
                        Span::EMPTY,
                    )),
                    field: field.into(),
                },
                Span::EMPTY,
            )
        };
        let bind = |name: &str, value_type: Option<ValueType>, value: Expression| Statement::Let {
            name: name.into(),
            value_type,
            value,
            span: Span::EMPTY,
        };
        let mut program = Program {
            types: vec![
                TypeDefinition::Function {
                    parameters: Vec::new(),
                    return_type: I32,
                    capture: CaptureKind::Once,
                    calling_convention: CallingConvention::Default,
                    variadic: false,
                },
                TypeDefinition::Record {
                    name: "tag".into(),
                    fields: vec![Field {
                        name: "id".into(),
                        value_type: I32,
                    }],
                    overlapping: false,
                    span: Span::EMPTY,
                },
                TypeDefinition::Access {
                    target: tag,
                    hold: Hold::Borrowed { mutable: true },
                    nullable: false,
                },
                TypeDefinition::Record {
                    name: "stored".into(),
                    fields: vec![Field {
                        name: "id".into(),
                        value_type: I32,
                    }],
                    overlapping: false,
                    span: Span::EMPTY,
                },
            ],
            globals: vec![
                Global {
                    name: "log".into(),
                    value_type: I32,
                    value: literal("0"),
                    span: Span::EMPTY,
                    constant: false,
                },
                Global {
                    name: "first".into(),
                    value_type: stored,
                    value: record(stored, vec![("id", literal("100"))]),
                    span: Span::EMPTY,
                    constant: false,
                },
            ],
            members: vec![uast_semantic::Member {
                of: TypeId(1),
                name: "end".into(),
                function: "tag_end".into(),
                role: uast_semantic::MemberRole::Finalizer,
            }],
            functions: vec![
                Function {
                    name: "tag_new".into(),
                    parameters: vec![Parameter::new("id", I32, Span::EMPTY)],
                    return_type: tag,
                    body: vec![Statement::Return {
                        value: record(tag, vec![("id", named("id"))]),
                    }],
                    span: Span::EMPTY,
                },
                Function {
                    name: "tag_end".into(),
                    parameters: vec![Parameter::new("t", writing, Span::EMPTY)],
                    return_type: ValueType::Unit,
                    body: vec![Statement::Assign {
                        name: "log".into(),
                        value: Expression::new(
                            ExpressionKind::Binary {
                                op: BinaryOp::Add,
                                left: Box::new(Expression::new(
                                    ExpressionKind::Binary {
                                        op: BinaryOp::Multiply,
                                        left: Box::new(named("log")),
                                        right: Box::new(literal("10")),
                                    },
                                    Span::EMPTY,
                                )),
                                right: Box::new(reached("t", "id")),
                            },
                            Span::EMPTY,
                        ),
                        span: Span::EMPTY,
                    }],
                    span: Span::EMPTY,
                },
                Function {
                    name: "total".into(),
                    parameters: Vec::new(),
                    return_type: I32,
                    body: vec![Statement::Return {
                        value: literal("0"),
                    }],
                    span: Span::EMPTY,
                },
                Function {
                    name: "run".into(),
                    parameters: Vec::new(),
                    return_type: I32,
                    body: vec![
                        bind(
                            "first",
                            Some(tag),
                            Expression::new(
                                ExpressionKind::Call {
                                    function: "tag_new".into(),
                                    arguments: vec![literal("1")],
                                },
                                Span::EMPTY,
                            ),
                        ),
                        bind(
                            "clos",
                            Some(fn_type),
                            Expression::new(
                                ExpressionKind::Closure {
                                    function: "total".into(),
                                    value_type: fn_type,
                                    captures: vec![Capture {
                                        name: "first".into(),
                                        mode: CaptureMode::ByValue,
                                    }],
                                },
                                Span::EMPTY,
                            ),
                        ),
                        Statement::Evaluate {
                            value: Expression::new(
                                ExpressionKind::CallValue {
                                    callee: Box::new(named("clos")),
                                    arguments: Vec::new(),
                                },
                                Span::EMPTY,
                            ),
                        },
                        Statement::Return {
                            value: named("log"),
                        },
                    ],
                    span: Span::EMPTY,
                },
            ],
            ..Program::default()
        };
        program.global_meta.insert(
            "first".into(),
            GlobalMeta {
                linkage: Linkage::Internal,
                ..GlobalMeta::default()
            },
        );
        program
    }

    #[test]
    fn file_local_global_rename_keeps_unread_finalizer_capture_timing() {
        let (merged, _, _) = merge_units(&[unit("unread.syn", unread_finalizer_capture_program())])
            .expect("merge succeeds");
        assert_eq!(
            merged.globals[1].name, "first",
            "an unread owned finalizer capture must keep its lexical global unchanged"
        );
        let total = merged
            .functions
            .iter()
            .find(|function| function.name == "total")
            .expect("total merged");
        assert_eq!(
            total.parameters.len(),
            0,
            "the unread owned capture target must stay lexical"
        );
        assert!(
            merged.check().is_ok(),
            "merged program must check: {:?}",
            merged.check()
        );
        let main_rs = rendered_main(&merged, "run", "unread_finalizer_capture");
        assert_eq!(
            run_rust(&main_rs, "unread-finalizer-capture"),
            1,
            "the unread owned capture's finalizer must run when the closure drops, before `return log`\n{main_rs}"
        );
    }

    fn vector_mask_program() -> Program {
        let fn_type = ValueType::Aggregate(TypeId(0));
        let mut program = Program {
            types: vec![TypeDefinition::Function {
                parameters: Vec::new(),
                return_type: I32,
                capture: CaptureKind::Immutable,
                calling_convention: CallingConvention::Default,
                variadic: false,
            }],
            globals: vec![Global {
                name: "mask".into(),
                value_type: U32X4,
                value: vector_zero(),
                span: Span::EMPTY,
                constant: false,
            }],
            functions: vec![
                Function {
                    name: "make_vec".into(),
                    parameters: Vec::new(),
                    return_type: U32X4,
                    body: vec![Statement::Return {
                        value: vector_zero(),
                    }],
                    span: Span::EMPTY,
                },
                Function {
                    name: "use_mask".into(),
                    parameters: Vec::new(),
                    return_type: I32,
                    body: vec![Statement::Return {
                        value: literal("0"),
                    }],
                    span: Span::EMPTY,
                },
                Function {
                    name: "run".into(),
                    parameters: Vec::new(),
                    return_type: I32,
                    body: vec![
                        Statement::Let {
                            name: "v".into(),
                            value_type: Some(U32X4),
                            value: vector_zero(),
                            span: Span::EMPTY,
                        },
                        Statement::Let {
                            name: "mask".into(),
                            value_type: None,
                            value: Expression::new(
                                ExpressionKind::Binary {
                                    op: BinaryOp::Less,
                                    left: Box::new(call_result("make_vec")),
                                    right: Box::new(named("v")),
                                },
                                Span::EMPTY,
                            ),
                            span: Span::EMPTY,
                        },
                        Statement::Let {
                            name: "clos".into(),
                            value_type: Some(fn_type),
                            value: Expression::new(
                                ExpressionKind::Closure {
                                    function: "use_mask".into(),
                                    value_type: fn_type,
                                    captures: vec![Capture {
                                        name: "mask".into(),
                                        mode: CaptureMode::ByValue,
                                    }],
                                },
                                Span::EMPTY,
                            ),
                            span: Span::EMPTY,
                        },
                        Statement::Return {
                            value: Expression::new(
                                ExpressionKind::CallValue {
                                    callee: Box::new(named("clos")),
                                    arguments: Vec::new(),
                                },
                                Span::EMPTY,
                            ),
                        },
                    ],
                    span: Span::EMPTY,
                },
            ],
            ..Program::default()
        };
        program.global_meta.insert(
            "mask".into(),
            GlobalMeta {
                linkage: Linkage::Internal,
                ..GlobalMeta::default()
            },
        );
        program
    }

    fn rendered_main(program: &Program, entry: &str, name: &str) -> String {
        let tree = compile_program(program, &HashSet::new(), Some(entry), name)
            .expect("merged program compiles");
        let files = render_crate(&tree).expect("merged program renders");
        files
            .iter()
            .find(|(path, _)| path == "src/main.rs")
            .map(|(_, contents)| contents.clone())
            .expect("src/main.rs emitted")
    }

    fn direct_call_closure_program() -> Program {
        let fn_type = ValueType::Aggregate(TypeId(0));
        let mut program = Program {
            types: vec![TypeDefinition::Function {
                parameters: vec![I32],
                return_type: I32,
                capture: CaptureKind::Immutable,
                calling_convention: CallingConvention::Default,
                variadic: false,
            }],
            globals: vec![Global {
                name: "x".into(),
                value_type: I32,
                value: literal("100"),
                span: Span::EMPTY,
                constant: false,
            }],
            functions: vec![
                Function {
                    name: "add_x".into(),
                    parameters: vec![Parameter::new("y", I32, Span::EMPTY)],
                    return_type: I32,
                    body: vec![Statement::Return {
                        value: Expression::new(
                            ExpressionKind::Binary {
                                op: BinaryOp::Add,
                                left: Box::new(Expression::new(
                                    ExpressionKind::Name("x".into()),
                                    Span::EMPTY,
                                )),
                                right: Box::new(Expression::new(
                                    ExpressionKind::Name("y".into()),
                                    Span::EMPTY,
                                )),
                            },
                            Span::EMPTY,
                        ),
                    }],
                    span: Span::EMPTY,
                },
                Function {
                    name: "run".into(),
                    parameters: Vec::new(),
                    return_type: I32,
                    body: vec![
                        Statement::Let {
                            name: "x".into(),
                            value_type: Some(I32),
                            value: literal("15"),
                            span: Span::EMPTY,
                        },
                        Statement::Let {
                            name: "clos".into(),
                            value_type: Some(fn_type),
                            value: Expression::new(
                                ExpressionKind::Closure {
                                    function: "add_x".into(),
                                    value_type: fn_type,
                                    captures: vec![Capture {
                                        name: "x".into(),
                                        mode: CaptureMode::ByValue,
                                    }],
                                },
                                Span::EMPTY,
                            ),
                            span: Span::EMPTY,
                        },
                        Statement::Let {
                            name: "direct".into(),
                            value_type: Some(I32),
                            value: Expression::new(
                                ExpressionKind::Call {
                                    function: "add_x".into(),
                                    arguments: vec![literal("5")],
                                },
                                Span::EMPTY,
                            ),
                            span: Span::EMPTY,
                        },
                        Statement::Return {
                            value: call_value("clos", literal("5")),
                        },
                    ],
                    span: Span::EMPTY,
                },
            ],
            ..Program::default()
        };
        program.global_meta.insert(
            "x".into(),
            GlobalMeta {
                linkage: Linkage::Internal,
                ..GlobalMeta::default()
            },
        );
        program
    }

    #[test]
    fn file_local_global_rename_keeps_nested_closure_capture_shadowing() {
        let program = nested_closure_shadow_program();
        let (merged, _, _) = merge_units(&[unit("nested.syn", program)]).expect("merge succeeds");
        assert_ne!(merged.globals[0].name, "x");
        for name in ["inner", "outer"] {
            let function = merged
                .functions
                .iter()
                .find(|function| function.name == name)
                .expect("closure target merged");
            assert_eq!(
                function.parameters[0].name, "x",
                "{name} must normalize its capture x into a leading parameter"
            );
        }
        let tree = compile_program(&merged, &HashSet::new(), Some("run"), "nested_closure")
            .expect("merged program compiles");
        let files = render_crate(&tree).expect("merged program renders");
        let main_rs = files
            .iter()
            .find(|(path, _)| path == "src/main.rs")
            .map(|(_, contents)| contents.clone())
            .expect("src/main.rs emitted");
        assert_eq!(
            run_rust(&main_rs, "nested-shadow"),
            20,
            "nested closures must compute captured x = 15 plus 5\n{main_rs}"
        );
    }

    #[test]
    fn file_local_global_rename_keeps_written_closure_capture_state() {
        let program = written_capture_program();
        let (merged, _, _) = merge_units(&[unit("state.syn", program)]).expect("merge succeeds");
        let bump_x = merged
            .functions
            .iter()
            .find(|function| function.name == "bump_x")
            .expect("bump_x merged");
        assert_eq!(
            bump_x.parameters.len(),
            1,
            "a written capture must not be lifted into a fresh copy"
        );
        assert!(
            merged.check().is_ok(),
            "merged program must check: {:?}",
            merged.check()
        );
        let main_rs = rendered_main(&merged, "run", "written_capture");
        assert_eq!(
            run_rust(&main_rs, "written-capture"),
            8,
            "writes to a captured variable must persist across closure calls\n{main_rs}"
        );
    }

    #[test]
    fn file_local_global_rename_keeps_mutable_closure_counter_state() {
        let program = mutable_counter_capture_program();
        let (merged, _, _) = merge_units(&[unit("counter.syn", program)]).expect("merge succeeds");
        let bump = merged
            .functions
            .iter()
            .find(|function| function.name == "bump")
            .expect("bump merged");
        assert_eq!(
            bump.parameters.len(),
            0,
            "a mutable closure must keep its captured state lexical instead of lifting it"
        );
        assert!(
            merged.check().is_ok(),
            "merged program must check: {:?}",
            merged.check()
        );
        let main_rs = rendered_main(&merged, "run", "mutable_counter");
        assert_eq!(
            run_rust(&main_rs, "mutable-counter"),
            12,
            "the second call must observe the first call's increment (1 then 2, not 1 then 1)\n{main_rs}"
        );
    }

    fn other_internal_x_unit_program() -> Program {
        let mut program = Program {
            globals: vec![Global {
                name: "x".into(),
                value_type: I32,
                value: literal("100"),
                span: Span::EMPTY,
                constant: false,
            }],
            functions: vec![Function {
                name: "other_x".into(),
                parameters: Vec::new(),
                return_type: I32,
                body: vec![Statement::Return { value: named("x") }],
                span: Span::EMPTY,
            }],
            ..Program::default()
        };
        program.global_meta.insert(
            "x".into(),
            GlobalMeta {
                linkage: Linkage::Internal,
                ..GlobalMeta::default()
            },
        );
        program
    }

    #[test]
    fn file_local_global_rename_lifts_read_only_mutable_closure_capture_across_units() {
        let mut shadow = closure_shadow_program();
        let TypeDefinition::Function { capture, .. } = &mut shadow.types[0] else {
            panic!("expected function type");
        };
        *capture = CaptureKind::Mutable;
        let (merged, _, _) = merge_units(&[
            unit("first.syn", shadow),
            unit("second.syn", other_internal_x_unit_program()),
        ])
        .expect("a read-only FnMut closure capture may be lifted");

        let names: Vec<&str> = merged
            .globals
            .iter()
            .map(|global| global.name.as_str())
            .collect();
        assert_eq!(names.len(), 2);
        assert_ne!(names[0], names[1]);
        assert!(
            names.iter().all(|name| name.starts_with("x__")),
            "both file-local x globals must be unit-qualified: {names:?}"
        );
        let add_x = merged
            .functions
            .iter()
            .find(|function| function.name == "add_x")
            .expect("add_x merged");
        assert_eq!(
            add_x
                .parameters
                .iter()
                .map(|parameter| parameter.name.as_str())
                .collect::<Vec<_>>(),
            ["x", "y"],
            "a read-only FnMut capture must lift into a leading parameter"
        );
        assert!(
            merged.check().is_ok(),
            "merged program must check: {:?}",
            merged.check()
        );
        let main_rs = rendered_main(&merged, "run", "mutable_read_only_shadow");
        assert_eq!(
            run_rust(&main_rs, "mutable-read-only-shadow"),
            20,
            "captured x = 15 plus y = 5 must be 20, not global x = 100 plus y = 5\n{main_rs}"
        );
    }

    #[test]
    fn file_local_global_rename_skips_target_with_direct_call() {
        let program = direct_call_closure_program();
        let (merged, _, _) = merge_units(&[unit("direct.syn", program)]).expect("merge succeeds");
        let add_x = merged
            .functions
            .iter()
            .find(|function| function.name == "add_x")
            .expect("add_x merged");
        assert_eq!(
            add_x.parameters.len(),
            1,
            "a direct caller fixes the target signature"
        );
        assert!(
            merged.check().is_ok(),
            "merged program must check: {:?}",
            merged.check()
        );
        let main_rs = rendered_main(&merged, "run", "direct_closure");
        assert_eq!(
            run_rust(&main_rs, "direct-closure"),
            20,
            "the closure must use its captured x = 15 while direct calls keep their arguments\n{main_rs}"
        );
    }

    #[test]
    fn merge_units_reports_declined_file_local_global_rename() {
        let mut differing = written_capture_program();
        differing.globals[0].value = literal("200");
        for (case, second) in [
            ("differing", differing),
            ("identical", written_capture_program()),
        ] {
            let error = merge_units(&[
                unit("first.syn", written_capture_program()),
                unit("second.syn", second),
            ])
            .expect_err("a file-local global that cannot be isolated must be refused");
            let text = error.to_string();
            assert!(
                text.contains("file-local global") && text.contains("\"x\""),
                "{case}: {text}"
            );
            assert!(
                text.contains("closure capture") && text.contains("first.syn"),
                "{case}: {text}"
            );
            assert!(
                text.contains("rename the capture"),
                "{case}: expected an actionable error: {text}"
            );
        }
    }

    #[test]
    fn file_local_global_rename_types_vector_capture() {
        let program = vector_mask_program();
        let (merged, _, _) = merge_units(&[unit("mask.syn", program)]).expect("merge succeeds");
        assert_eq!(merged.globals[0].name, "mask__0");
        let use_mask = merged
            .functions
            .iter()
            .find(|function| function.name == "use_mask")
            .expect("use_mask merged");
        assert_eq!(use_mask.parameters.len(), 1);
        assert_eq!(use_mask.parameters[0].name, "mask");
        assert_eq!(
            use_mask.parameters[0].value_type, U32X4,
            "a comparison of call results stays a vector"
        );
        assert!(
            merged.check().is_ok(),
            "merged program must check: {:?}",
            merged.check()
        );
        let main_rs = rendered_main(&merged, "run", "vector_mask");
        assert!(
            main_rs.contains("fn use_mask ( mut mask : [ u32 ;"),
            "the kernel must take a [u32; 4] mask, not a bool:\n{main_rs}"
        );
        assert!(
            !main_rs.contains("fn use_mask ( mut mask : bool"),
            "the kernel must not take a bool mask:\n{main_rs}"
        );
        assert_eq!(
            run_rust_with_wide(&main_rs, "vector-mask"),
            0,
            "the rendered closure must pass its [u32; 4] mask to use_mask:\n{main_rs}"
        );
    }

    #[test]
    fn run_rust_refuses_existing_temp_directory() {
        let dir = std::env::temp_dir().join(format!(
            "uast-translate-closure-existing-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let result = std::panic::catch_unwind(|| run_rust("fn main() {}", "existing"));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            result.is_err(),
            "run_rust must not reuse an existing temp directory"
        );
    }

    #[test]
    fn private_temp_dir_is_owner_only_and_refuses_existing() {
        let dir = std::env::temp_dir().join(format!(
            "uast-translate-private-{}-{}",
            std::process::id(),
            line!()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        create_private_dir(&dir).expect("create private temp directory");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o700);
        }
        assert!(
            create_private_dir(&dir).is_err(),
            "an existing directory must be refused"
        );
        std::fs::remove_dir_all(&dir).expect("remove temp directory");
    }

    #[test]
    fn unit_qualified_function_name_avoids_interface_method_function() {
        let internal_helper = || Function {
            name: "helper".into(),
            parameters: Vec::new(),
            return_type: I32,
            body: vec![Statement::Return {
                value: literal("1"),
            }],
            span: Span::EMPTY,
        };
        let mut first = Program {
            types: vec![
                TypeDefinition::Interface {
                    name: "Reader".into(),
                    methods: vec![InterfaceMethod {
                        name: "read".into(),
                        function: "helper__0".into(),
                        parameters: vec![Parameter::new(
                            "self",
                            ValueType::Reference(TypeId(1)),
                            Span::EMPTY,
                        )],
                        return_type: I32,
                    }],
                    span: Span::EMPTY,
                },
                TypeDefinition::Access {
                    target: ValueType::Aggregate(TypeId(0)),
                    hold: Hold::Borrowed { mutable: false },
                    nullable: false,
                },
            ],
            functions: vec![internal_helper()],
            ..Program::default()
        };
        first.function_meta.insert(
            "helper".into(),
            FunctionMeta {
                linkage: Linkage::Internal,
                ..FunctionMeta::default()
            },
        );
        let mut second = Program {
            functions: vec![internal_helper()],
            ..Program::default()
        };
        second.function_meta.insert(
            "helper".into(),
            FunctionMeta {
                linkage: Linkage::Internal,
                ..FunctionMeta::default()
            },
        );

        let (program, _, _) = merge_units(&[unit("reader.syn", first), unit("writer.syn", second)])
            .expect("merge succeeds");
        assert!(
            program.check().is_ok(),
            "merged program must check: {:?}",
            program.check()
        );
        assert_eq!(program.interface_method("helper__0"), Some((TypeId(0), 0)));
        let mut functions: Vec<&str> = program
            .functions
            .iter()
            .map(|function| function.name.as_str())
            .collect();
        functions.sort();
        assert_eq!(functions, ["helper__0_1", "helper__1"]);
    }
}
