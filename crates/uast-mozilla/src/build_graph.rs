use crate::backend::{self, Backend};
use crate::global_config::{GlobalConfig, global_tree_path};
use crate::resolve::{
    canonical_target, display, is_same_checkout, mozinfo_path, no_export, other_tree, skipped,
};
use crate::{EXPORT_DIR, MOZINFO, Record, dist_include, export_files::exported};
use anyhow::{Context, Result, bail, ensure};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use uast_build::{
    BuildGraph, BuildSelection, Platform, PlatformNames, Target, TargetKind, Toolchain,
};
use uast_core::ProgressSink;

/// Reads the configured Mozilla build of `root` for `selection`.
pub(crate) fn build_graph(
    root: &Path,
    selection: &BuildSelection,
    sink: &dyn ProgressSink,
) -> Result<BuildGraph> {
    let root = root
        .canonicalize()
        .with_context(|| format!("find {}", root.display()))?;
    let build_dir = mozilla_build_dir(&root, selection)?;
    let export = exported(&root, &build_dir).with_context(|| no_export(&root, &build_dir))?;
    if let Some(origin) = &export.tree
        && !is_same_checkout(origin, &root)
    {
        bail!("{}", other_tree(&origin.display_path(), &root));
    }
    let record = Record::open(&root, export)?;
    let graph = mozilla_graph(&root, &record, &selection.targets, sink)?;
    Ok(graph)
}

/// The build directory to read, relative to `root`.
fn mozilla_build_dir(root: &Path, selection: &BuildSelection) -> Result<String> {
    if let Some(dir) = &selection.build_dir {
        let dir = dir.trim_end_matches('/');
        ensure!(
            mozinfo_path(root, dir).is_some(),
            "{}",
            no_export(root, dir)
        );
        return Ok(dir.to_string());
    }
    let dirs = mozilla_build_dirs(root);
    match dirs.as_slice() {
        [] => Err(anyhow::anyhow!("{}", no_export(root, EXPORT_DIR))),
        [one] => Ok(one.clone()),
        many => {
            if many.iter().any(|dir| dir == EXPORT_DIR) {
                Ok(EXPORT_DIR.to_string())
            } else {
                Err(anyhow::anyhow!(
                    "{} exported Mozilla builds are here ({}); pass --build-dir naming one",
                    many.len(),
                    many.join(", ")
                ))
            }
        }
    }
}

/// The exported build directories under `root`, relative to it, and its
/// `obj-*` siblings that say they were built from it.
fn mozilla_build_dirs(root: &Path) -> Vec<String> {
    let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let mut found: Vec<String> = vec![];
    let depth = 2;
    let mut pending: VecDeque<(PathBuf, usize)> = VecDeque::from([(root.clone(), 0)]);
    while let Some((here, level)) = pending.pop_front() {
        let has_mozinfo = std::fs::read_dir(&here).is_ok_and(|entries| {
            entries.flatten().any(|entry| {
                entry.file_name() == MOZINFO
                    || (entry.file_name() == "build" && entry.path().join(MOZINFO).is_file())
            })
        });
        if has_mozinfo {
            if let Ok(relative) = here.strip_prefix(&root)
                && !relative.as_os_str().is_empty()
            {
                found.push(display(relative));
            }
            continue;
        }
        if level >= depth {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&here) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with('.') || skipped(&name) {
                continue;
            }
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                pending.push_back((entry.path(), level + 1));
            }
        }
    }
    if let Some(parent) = root.parent() {
        let mut siblings: Vec<String> = std::fs::read_dir(parent)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name();
                let name = name.to_string_lossy().into_owned();
                name.starts_with("obj-").then_some(name)
            })
            .collect();
        siblings.sort();
        for name in siblings {
            let label = format!("../{name}");
            if found.contains(&label) {
                continue;
            }
            let path = parent.join(&name);
            let matches = matches!(
                crate::exports_tree(&path, &root),
                crate::TreeMatch::Ours | crate::TreeMatch::Unknown
            );
            if matches && mozinfo_path(&root, &label).is_some() {
                found.push(label);
            }
        }
    }
    found.sort();
    found.dedup();
    found
}

/// The targets a configured Mozilla build's export describes, each a source
/// directory's `backend.mk`.
fn mozilla_graph(
    root: &Path,
    record: &Record,
    selected: &[String],
    sink: &dyn ProgressSink,
) -> Result<BuildGraph> {
    let export = &record.files;
    let build_dir = record.build_dir();
    ensure!(
        !export.backends.is_empty(),
        "the export in {} holds no backend.mk, so no directory's sources are known: run \
         `mach build-backend` there",
        export.mozinfo
    );
    let global = GlobalConfig::read(root, &build_dir).unwrap_or_default();
    let mut described: Vec<(String, Backend)> = vec![];
    let mut modules: Vec<String> = vec![];
    for file in &export.backends {
        let Some(directory) = file.strip_suffix("/backend.mk") else {
            continue;
        };
        let module = backend::source_dir_in(directory, Some(&build_dir));
        let parsed = backend::read(root, file)
            .with_context(|| format!("read {file} from the configured build"))?;
        modules.push(module.clone());
        described.push((module, parsed));
    }
    let manifest = dist_include::resolve(root, &build_dir, &modules);
    let mut targets: BTreeMap<String, Target> = BTreeMap::new();
    let mut by_object: BTreeMap<String, String> = BTreeMap::new();
    let mut by_library: BTreeMap<String, String> = BTreeMap::new();
    let mut generated: BTreeMap<String, String> = BTreeMap::new();
    let mut label_compiler: BTreeMap<String, Option<String>> = BTreeMap::new();
    let mut unavailable: BTreeMap<String, String> = BTreeMap::new();
    for (module, parsed) in &described {
        let label = backend::label(module);
        let mut sources: Vec<String> = vec![];
        for source in &parsed.sources {
            let Some(path) = backend::tree_path(module, source) else {
                continue;
            };
            if !root.join(&path).is_file() {
                generated.entry(label.clone()).or_insert(path);
                continue;
            }
            if !sources.contains(&path) {
                sources.push(path);
            }
        }
        for header in &parsed.exports {
            let Some(path) = backend::export_path(module, header) else {
                continue;
            };
            if !root.join(&path).is_file() || sources.contains(&path) {
                continue;
            }
            sources.push(path);
        }
        for path in &manifest {
            let parent = Path::new(path).parent().map(display).unwrap_or_default();
            if parent == *module && !sources.contains(path) {
                sources.push(path.clone());
            }
        }
        let mut include_dirs: Vec<String> = vec![];
        for dir in parsed
            .include_dirs
            .iter()
            .filter_map(|dir| backend::tree_path(module, dir))
            .chain(
                global
                    .include_dirs
                    .iter()
                    .filter_map(|dir| global_tree_path(dir)),
            )
        {
            if root.join(&dir).is_dir() && !include_dirs.contains(&dir) {
                include_dirs.push(dir);
            }
        }
        for object in &parsed.objects {
            by_object.insert(object.clone(), label.clone());
            by_object.insert(
                join_object(&build_dir, module, &format!("{object}.o")),
                label.clone(),
            );
        }
        if let Some(library) = &parsed.library {
            by_library.insert(library.clone(), label.clone());
        }
        if let Some(first) = parsed.unified.first() {
            unavailable.insert(
                label.clone(),
                format!(
                    "UNIFIED_CPPSRCS: {label} is compiled as unified translation units the build \
                     writes ({first}), and the steps that write them are not carried out yet, so \
                     the directory is not translated"
                ),
            );
            for unified in &parsed.unified {
                let object = backend::object_name(unified);
                by_object.insert(object.clone(), label.clone());
                by_object.insert(
                    join_object(&build_dir, module, &format!("{object}.o")),
                    label.clone(),
                );
            }
            continue;
        }

        let kind = if parsed.program {
            TargetKind::Executable
        } else if parsed.shared {
            TargetKind::SharedLibrary
        } else {
            TargetKind::StaticLibrary
        };
        let mut defines = global.defines.clone();
        defines.extend(parsed.defines.iter().cloned());
        let mut cflags = global.flags.clone();
        cflags.extend(parsed.flags.iter().cloned());
        let global_cpp: Vec<String> = global
            .flags
            .iter()
            .chain(&global.flags_cpp)
            .cloned()
            .collect();
        let global_c: Vec<String> = global
            .flags
            .iter()
            .chain(&global.flags_c)
            .cloned()
            .collect();
        let mut cflags_cc = vec![];
        let mut cc_written = parsed.cpp_flags_written;
        if cc_written {
            cflags_cc.extend(global_cpp.iter().cloned());
            cflags_cc.extend(parsed.flags_cpp.iter().cloned());
        } else if !global_cpp.is_empty() {
            cflags_cc.extend(global_cpp.iter().cloned());
            cflags_cc.extend(parsed.flags.iter().cloned());
            cflags_cc.extend(parsed.flags_cpp.iter().cloned());
            cc_written = true;
        }
        let mut cflags_c = vec![];
        let mut c_written = parsed.c_flags_written;
        if c_written {
            cflags_c.extend(global_c.iter().cloned());
            cflags_c.extend(parsed.flags_c.iter().cloned());
        } else if !global_c.is_empty() {
            cflags_c.extend(global_c.iter().cloned());
            cflags_c.extend(parsed.flags.iter().cloned());
            cflags_c.extend(parsed.flags_c.iter().cloned());
            c_written = true;
        }
        let compiler = parsed
            .compiler
            .clone()
            .or_else(|| global.compiler.clone())
            .or_else(|| global.cc_compiler.clone());
        label_compiler.insert(label.clone(), compiler.clone());
        let mut target = Target::new(kind, compiler.unwrap_or_default());
        target.sources = sources;
        target.defines = defines;
        target.include_dirs = include_dirs;
        target.cflags = cflags;
        if c_written {
            target.cflags_c = cflags_c;
        }
        if cc_written {
            target.cflags_cc = cflags_cc;
        }
        targets.insert(label, target);
    }

    for (module, parsed) in &described {
        let label = backend::label(module);
        let Some(target) = targets.get_mut(&label) else {
            continue;
        };
        let mut deps: Vec<String> = vec![];
        let mut depend_on = |other: Option<&String>| {
            if let Some(other) = other
                && *other != label
                && !deps.contains(other)
            {
                deps.push(other.clone());
            }
        };
        for object in &parsed.links {
            let key = join_object(&build_dir, module, object);
            let owner = by_object
                .get(&key)
                .or_else(|| by_object.get(&backend::object_name(object)));
            depend_on(owner);
        }
        for library in parsed.static_libs.iter().chain(&parsed.shared_libs) {
            for name in library_names(library) {
                depend_on(by_library.get(&name));
            }
        }
        deps.sort();
        target.deps = deps;
    }
    for (label, first) in &generated {
        sink.warn(&format!(
            "{label}: its sources are written by the build ({first}), and the steps that \
             write them are not carried out yet, so it is not translated"
        ));
    }
    let mut toolchains: BTreeMap<String, Toolchain> = BTreeMap::new();
    for (label, compiler) in &label_compiler {
        let Some(target) = targets.get_mut(label) else {
            continue;
        };
        let Some(cxx) = compiler else {
            continue;
        };
        let c = match cxx.ends_with("++") {
            true => cxx.trim_end_matches("++").to_string(),
            false => cxx.clone(),
        };
        toolchains.entry(c.clone()).or_insert_with(|| Toolchain {
            c: Some(c.clone()),
            cxx: Some(cxx.clone()),
            asm: None,
        });
        target.toolchain = c;
    }

    if selected.is_empty()
        && let Some(message) = unavailable.values().next()
    {
        bail!("{message}");
    }
    let default_targets = if selected.is_empty() {
        let not_read: BTreeSet<&str> = generated.keys().map(String::as_str).collect();
        let mut kept: BTreeSet<&str> = targets
            .keys()
            .map(String::as_str)
            .filter(|label| !not_read.contains(label))
            .collect();
        let mut pending: Vec<&str> = kept.iter().copied().collect();
        while let Some(label) = pending.pop() {
            let Some(target) = targets.get(label) else {
                continue;
            };
            for dep in &target.deps {
                if not_read.contains(dep.as_str()) && kept.remove(dep.as_str()) {
                    pending.push(dep);
                }
            }
        }
        if kept.is_empty() {
            kept = targets.keys().map(String::as_str).collect();
        }
        let depended: BTreeSet<&str> = targets
            .values()
            .flat_map(|t| t.deps.iter().map(String::as_str))
            .filter(|dep| kept.contains(dep))
            .collect();
        let mut tops: Vec<String> = kept
            .iter()
            .filter(|label| !depended.contains(**label))
            .map(|label| label.to_string())
            .collect();
        if tops.is_empty() {
            tops = kept.iter().map(|label| label.to_string()).collect();
        }
        tops
    } else {
        let mut chosen = vec![];
        for label in selected {
            let canonical = canonical_target(label);
            if let Some(message) = unavailable
                .get(label)
                .or_else(|| unavailable.get(&canonical))
            {
                bail!("{message}");
            }
            ensure!(
                targets.contains_key(label.as_str()) || targets.contains_key(&canonical),
                "the configured Mozilla build has no target {label} (a directory is named as \
                 `path/from/root:target`); {} directories are described",
                described.len()
            );
            chosen.push(canonical);
        }
        let mut pending = chosen.clone();
        let mut seen: BTreeSet<String> = BTreeSet::new();
        while let Some(label) = pending.pop() {
            if !seen.insert(label.clone()) {
                continue;
            }
            if let Some(message) = unavailable.get(&label) {
                bail!("{message}");
            }
            if let Some(target) = targets.get(&label) {
                pending.extend(target.deps.iter().cloned());
            }
        }
        chosen
    };
    let mut platforms = PlatformNames::default();
    if let Some(os) = &record.info.os {
        platforms.os.insert(os.clone());
    }
    if let Some(cpu) = &record.info.processor {
        platforms.cpu.insert(cpu.clone());
    }
    let configured = match (&record.info.os, &record.info.processor) {
        (Some(os), Some(cpu)) => Some(Platform {
            os: os.clone(),
            cpu: cpu.clone(),
        }),
        _ => None,
    };
    Ok(BuildGraph {
        system: uast_build::BuildSystem::Mozilla,
        build_dir,
        targets,
        default_targets,
        toolchains,
        platforms,
        configured,
        unknown: Vec::new(),
    })
}

/// An object as the object tree names it, relative to the export's own
/// directory.
fn join_object(build_dir: &str, directory: &str, path: &str) -> String {
    let (mut base, path) = match path
        .strip_prefix("$(DEPTH)")
        .or_else(|| path.strip_prefix("$(topobjdir)"))
    {
        Some(rest) => {
            let rest = rest.trim_start_matches('/');
            let mut parts: Vec<&str> = rest.split('/').filter(|p| !p.is_empty()).collect();
            let spelling = build_dir.trim_end_matches('/');
            let mut prefixes: Vec<Vec<&str>> = vec![
                spelling.split('/').filter(|c| !c.is_empty()).collect(),
                spelling
                    .trim_start_matches("../")
                    .split('/')
                    .filter(|c| !c.is_empty())
                    .collect(),
            ];
            prefixes.sort_by_key(|prefix| std::cmp::Reverse(prefix.len()));
            for prefix in prefixes {
                if !prefix.is_empty()
                    && parts.len() > prefix.len()
                    && parts[..prefix.len()] == prefix[..]
                {
                    parts.drain(..prefix.len());
                    break;
                }
            }
            (vec![], parts.join("/"))
        }
        None => (
            directory
                .split('/')
                .filter(|c| !c.is_empty())
                .map(str::to_string)
                .collect(),
            path.to_string(),
        ),
    };
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                base.pop();
            }
            _ => base.push(part.to_string()),
        }
    }
    format!("{build_dir}/{}", base.join("/"))
}

/// The library names a link line names a library by: the file's name without
/// its extension, and without the `lib` prefix.
fn library_names(path: &str) -> Vec<String> {
    let file = path.rsplit('/').next().unwrap_or(path);
    let stem = match file.rsplit_once('.') {
        Some((stem, _)) => stem,
        None => file,
    };
    let mut names = vec![stem.to_string()];
    if let Some(bare) = stem.strip_prefix("lib")
        && !bare.is_empty()
    {
        names.push(bare.to_string());
    }
    names
}
