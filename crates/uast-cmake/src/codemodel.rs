use crate::cmake_extractor::HOST_TOOLCHAIN;
use crate::cmake_paths::{is_header_source, label, push_unique, relative_directory};
use crate::cmake_target_type::CmakeTargetType;
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use uast_build::{
    BuildError, CompilerInvocation, Target, absolute_from, graph_path, lexical_absolute,
    probe_may_run, split_words,
};

/// The targets CMake's File API `codemodel-v2` reply describes.
#[derive(Debug, Clone)]
pub(crate) struct Codemodel {
    pub targets: BTreeMap<String, Target>,
}

impl Codemodel {
    /// Loads the codemodel under `build_dir`, when the build wrote one.
    pub(crate) fn load(build_dir: &Path, root: &Path) -> Result<Option<Self>, BuildError> {
        let build_dir = lexical_absolute(build_dir);
        let root = lexical_absolute(root);
        let Some((reply_dir, codemodel_path)) = find_codemodel(&build_dir) else {
            return Ok(None);
        };
        let text = std::fs::read_to_string(&codemodel_path).map_err(|error| {
            BuildError::new(format!("cannot read {}: {error}", codemodel_path.display()))
        })?;
        let value: Value = serde_json::from_str(&text).map_err(|error| {
            BuildError::new(format!(
                "{}: not valid CMake File API JSON: {error}",
                codemodel_path.display()
            ))
        })?;
        let configurations = value
            .get("configurations")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let mut targets = BTreeMap::new();
        let mut id_to_label: BTreeMap<String, String> = BTreeMap::new();
        let mut name_to_label: BTreeMap<String, String> = BTreeMap::new();
        let mut raw_deps: Vec<(String, Vec<String>)> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        for configuration in &configurations {
            let Some(references) = configuration.get("targets").and_then(Value::as_array) else {
                continue;
            };
            for reference in references {
                let Some(object) = reference.as_object() else {
                    continue;
                };
                let Some(json_file) = object.get("jsonFile").and_then(Value::as_str) else {
                    continue;
                };
                let fallback_name = object.get("name").and_then(Value::as_str).unwrap_or("");
                let id = object.get("id").and_then(Value::as_str).unwrap_or("");
                let target_path = [reply_dir.join(json_file), build_dir.join(json_file)]
                    .into_iter()
                    .find(|path| path.is_file());
                let Some(target_path) = target_path else {
                    return Err(BuildError::new(format!(
                        "CMake File API target file {json_file} referenced by {} is missing",
                        codemodel_path.display()
                    )));
                };
                let target_text = read_file(&target_path, "CMake File API target")?;
                let target_value: Value = serde_json::from_str(&target_text)
                    .map_err(|error| invalid_json(&target_path, error))?;
                let Some(target_object) = target_value.as_object() else {
                    return Err(BuildError::new(format!(
                        "{}: CMake File API target is not a JSON object",
                        target_path.display()
                    )));
                };
                let name = target_object
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or(fallback_name);
                if !seen.insert(name.to_string()) {
                    if let Some(existing) = name_to_label.get(name) {
                        id_to_label.insert(id.to_string(), existing.clone());
                    }
                    continue;
                }
                let type_name = target_object
                    .get("type")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let source_dir = target_source_dir(target_object, &root);
                let label = label(&relative_directory(&root, &source_dir), name);
                let mut target = Target::new(
                    CmakeTargetType::from_name(type_name).target_kind(),
                    HOST_TOOLCHAIN,
                );
                read_sources(target_object, &mut target, &source_dir, &root);
                if let Some(groups) = target_object.get("compileGroups").and_then(Value::as_array) {
                    for group in groups {
                        read_compile_group(&mut target, group, &source_dir, &build_dir, &root)?;
                    }
                }
                let mut dependencies = Vec::new();
                if let Some(list) = target_object.get("dependencies").and_then(Value::as_array) {
                    for dependency in list {
                        if let Some(id) = dependency.get("id").and_then(Value::as_str) {
                            dependencies.push(id.to_string());
                        } else if let Some(name) = dependency.get("name").and_then(Value::as_str) {
                            dependencies.push(name.to_string());
                        }
                    }
                }
                read_artifacts(target_object, &mut target, &build_dir, &root);
                targets.insert(label.clone(), target);
                id_to_label.insert(id.to_string(), label.clone());
                if let Some(target_id) = target_object.get("id").and_then(Value::as_str) {
                    id_to_label.insert(target_id.to_string(), label.clone());
                }
                name_to_label.insert(name.to_string(), label.clone());
                raw_deps.push((label, dependencies));
            }
        }
        for (label, references) in raw_deps {
            let mut resolved = Vec::new();
            for reference in references {
                if let Some(dependency) = id_to_label
                    .get(&reference)
                    .or_else(|| name_to_label.get(&reference))
                    && dependency != &label
                {
                    resolved.push(dependency.clone());
                }
            }
            if let Some(target) = targets.get_mut(&label) {
                for dependency in resolved {
                    push_unique(&mut target.deps, dependency);
                }
            }
        }
        Ok(Some(Self { targets }))
    }
}

fn find_codemodel(build_dir: &Path) -> Option<(PathBuf, PathBuf)> {
    let candidates = [
        build_dir.join(".cmake/api/v1/reply"),
        build_dir.join("reply"),
        build_dir.join("cmake/api/v1/reply"),
        build_dir.to_path_buf(),
    ];
    for directory in candidates {
        let Ok(entries) = std::fs::read_dir(&directory) else {
            continue;
        };
        let mut found: Vec<(String, PathBuf)> = entries
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                (name.starts_with("codemodel-v2-") && name.ends_with(".json"))
                    .then(|| (name, entry.path()))
            })
            .collect();
        found.sort();
        if let Some((_, path)) = found.pop() {
            return Some((directory, path));
        }
    }
    None
}

fn invalid_json(path: &Path, error: serde_json::Error) -> BuildError {
    BuildError::new(format!(
        "{}: not valid CMake File API JSON: {error}",
        path.display()
    ))
}

fn read_file(path: &Path, what: &str) -> Result<String, BuildError> {
    std::fs::read_to_string(path)
        .map_err(|error| BuildError::new(format!("cannot read {what} {}: {error}", path.display())))
}

fn target_source_dir(target: &serde_json::Map<String, Value>, root: &Path) -> PathBuf {
    target
        .get("paths")
        .and_then(Value::as_object)
        .and_then(|paths| paths.get("source"))
        .and_then(Value::as_str)
        .map(|source| absolute_from(root, Path::new(source)))
        .unwrap_or_else(|| root.to_path_buf())
}

fn read_sources(
    target_object: &serde_json::Map<String, Value>,
    target: &mut Target,
    source_dir: &Path,
    root: &Path,
) {
    let Some(sources) = target_object.get("sources").and_then(Value::as_array) else {
        return;
    };
    for source in sources {
        let path = source
            .as_str()
            .or_else(|| source.get("path").and_then(Value::as_str));
        let Some(path) = path else {
            continue;
        };
        let location = graph_path(root, absolute_from(source_dir, Path::new(path)));
        if is_header_source(&location) {
            push_unique(&mut target.public, location.clone());
        }
        push_unique(&mut target.sources, location);
    }
}

fn read_artifacts(
    target_object: &serde_json::Map<String, Value>,
    target: &mut Target,
    build_dir: &Path,
    root: &Path,
) {
    let Some(artifacts) = target_object.get("artifacts").and_then(Value::as_array) else {
        return;
    };
    for artifact in artifacts {
        let path = artifact
            .as_str()
            .or_else(|| artifact.get("path").and_then(Value::as_str));
        let Some(path) = path else {
            continue;
        };
        let location = graph_path(root, absolute_from(build_dir, Path::new(path)));
        push_unique(&mut target.outputs, location);
    }
}

fn read_compile_group(
    target: &mut Target,
    group: &Value,
    source_dir: &Path,
    build_dir: &Path,
    root: &Path,
) -> Result<(), BuildError> {
    let Some(object) = group.as_object() else {
        return Ok(());
    };
    if let Some(includes) = object.get("includes").and_then(Value::as_array) {
        for include in includes {
            let path = include
                .as_str()
                .or_else(|| include.get("path").and_then(Value::as_str));
            let Some(path) = path else {
                continue;
            };
            let location = graph_path(root, absolute_from(source_dir, Path::new(path)));
            push_unique(&mut target.include_dirs, location);
        }
    }
    if let Some(defines) = object.get("defines").and_then(Value::as_array) {
        for define in defines {
            if let Some(text) = define_text(define) {
                push_define(target, &text);
            }
        }
    }
    if let Some(fragments) = object
        .get("compileCommandFragments")
        .and_then(Value::as_array)
    {
        for fragment in fragments {
            let text = fragment
                .as_str()
                .or_else(|| fragment.get("fragment").and_then(Value::as_str));
            if let Some(text) = text {
                apply_fragment(target, text, source_dir, build_dir, root);
            }
        }
    }
    if let Some(command) = object.get("compileCommand").and_then(Value::as_str) {
        apply_invocation(target, command, build_dir, root)?;
    }
    Ok(())
}

fn define_text(define: &Value) -> Option<String> {
    match define {
        Value::String(text) => Some(text.clone()),
        Value::Object(object) => {
            if let Some(text) = object.get("define").and_then(Value::as_str) {
                return Some(text.to_string());
            }
            let name = object.get("name").and_then(Value::as_str)?;
            match object.get("value").and_then(Value::as_str) {
                Some(value) if !value.is_empty() => Some(format!("{name}={value}")),
                _ => Some(name.to_string()),
            }
        }
        _ => None,
    }
}

fn push_define(target: &mut Target, define: &str) {
    let text = define.strip_prefix("-D").unwrap_or(define);
    if !text.is_empty() {
        push_unique(&mut target.defines, text.to_string());
    }
}

fn apply_fragment(
    target: &mut Target,
    text: &str,
    source_dir: &Path,
    build_dir: &Path,
    root: &Path,
) {
    let tokens = split_words(text).unwrap_or_else(|_| vec![text.trim().to_string()]);
    let mut index = 0;
    while index < tokens.len() {
        let token = &tokens[index];
        if matches!(
            token.as_str(),
            "-D" | "-I" | "-isystem" | "-iquote" | "-idirafter"
        ) && let Some(value) = tokens.get(index + 1)
        {
            if token == "-D" {
                push_define(target, value);
            } else {
                let base = if token == "-I" { build_dir } else { source_dir };
                let location = graph_path(root, absolute_from(base, Path::new(value)));
                push_unique(&mut target.include_dirs, location);
            }
            index += 2;
            continue;
        }
        if let Some(define) = token.strip_prefix("-D").filter(|value| !value.is_empty()) {
            push_define(target, define);
        } else if let Some(include) = token.strip_prefix("-I").filter(|value| !value.is_empty()) {
            let location = graph_path(root, absolute_from(build_dir, Path::new(include)));
            push_unique(&mut target.include_dirs, location);
        } else if !token.is_empty() {
            push_unique(&mut target.cflags, token.clone());
        }
        index += 1;
    }
}

fn apply_invocation(
    target: &mut Target,
    command: &str,
    working_dir: &Path,
    root: &Path,
) -> Result<(), BuildError> {
    let invocation = CompilerInvocation::from_command_line(command)
        .map_err(|error| BuildError::new(format!("CMake File API compile command: {error}")))?;
    if let Some(compiler) = uast_build::compiler_path(&invocation.compiler, working_dir) {
        probe_may_run(&compiler, root)?;
    }
    for include in &invocation.includes {
        let location = graph_path(root, absolute_from(working_dir, Path::new(include)));
        push_unique(&mut target.include_dirs, location);
    }
    for define in &invocation.defines {
        push_define(target, define);
    }
    for flag in &invocation.flags {
        push_unique(&mut target.cflags, flag.clone());
    }
    Ok(())
}
