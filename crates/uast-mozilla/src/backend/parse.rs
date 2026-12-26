use super::Backend;
use crate::MOZINFO;
use crate::resolve::portable_path;
use anyhow::Result;
use std::collections::BTreeMap;
use std::path::Path;

/// The name a directory's target is known by: its last component, made an
/// identifier (`xpcom/components` -> `components`).
pub fn name(directory: &str) -> String {
    let last = directory.rsplit('/').next().unwrap_or(directory);
    let cleaned: String = last
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    if cleaned.is_empty() {
        "root".to_string()
    } else if cleaned.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
        cleaned
    } else {
        format!("_{cleaned}")
    }
}

/// The label of a directory's target: `//path/from/root:name`.
pub fn label(directory: &str) -> String {
    format!("//{directory}:{}", name(directory))
}

/// The source directory a `backend.mk` describes, from its path in the
/// export: the object directory mirrors the source tree, so the directory
/// below `build_dir` (`<build>/xpcom/base`) is the source directory
/// `xpcom/base` (and `build_dir` itself the root).
pub fn source_dir(object_directory: &str) -> String {
    source_dir_in(object_directory, None)
}

/// [`source_dir`] for an export kept in `build_dir`, which may be more than
/// one component deep (`out/uast-to-rust`).
pub fn source_dir_in(object_directory: &str, build_dir: Option<&str>) -> String {
    let rest = match build_dir {
        Some(dir) if object_directory == dir => "",
        Some(dir) => match object_directory
            .strip_prefix(dir)
            .and_then(|rest| rest.strip_prefix('/'))
        {
            Some(rest) => rest,
            None => {
                let name = dir.trim_end_matches('/');
                let name = name.rsplit('/').next().unwrap_or(name);
                let at = object_directory.find(&format!("/{name}/"));
                match at {
                    Some(at) => &object_directory[at + name.len() + 2..],
                    None => object_directory
                        .split_once('/')
                        .map_or("", |(_, rest)| rest),
                }
            }
        },
        None => object_directory
            .split_once('/')
            .map_or("", |(_, rest)| rest),
    };
    rest.trim_matches('/').to_string()
}

/// A source or include directory the fragment writes, as a path from the
/// source root.
pub fn tree_path(directory: &str, path: &str) -> Option<String> {
    let mut components: Vec<String> = match path.contains("$(") || path.contains("${") {
        true => vec![],
        false if path.starts_with('/') => vec![],
        false => split_path(directory),
    };
    let mut rest = path;
    while let Some(at) = rest.find(['$', '/']) {
        let (word, tail) = rest.split_at(at);
        if !word.is_empty() {
            components.push(word.to_string());
        }
        rest = tail;
        if let Some(variable) = rest.strip_prefix("$(") {
            let (variable, after) = variable.split_once(')')?;
            match variable {
                "srcdir" => components.extend(split_path(directory)),
                "topsrcdir" | "MOZILLA_DIR" | "CURDIR" | "DEPTH" | "topobjdir" | "DIST" => {}
                _ => return None,
            }
            rest = after.strip_prefix('/').unwrap_or(after);
            continue;
        }
        if let Some(variable) = rest.strip_prefix("${") {
            let (variable, after) = variable.split_once('}')?;
            match variable {
                "srcdir" => components.extend(split_path(directory)),
                "topsrcdir" | "MOZILLA_DIR" | "CURDIR" | "DEPTH" | "topobjdir" => {}
                _ => return None,
            }
            rest = after.strip_prefix('/').unwrap_or(after);
            continue;
        }
        rest = rest.get(1..).unwrap_or_default();
    }
    if !rest.is_empty() {
        components.push(rest.to_string());
    }
    relative(&components)
}

/// The canonical form of a list of path components, from the root: `..`
/// takes one back, `.` and empties stand for nothing, and a path that leads
/// out of the tree is `None`.
pub fn relative(components: &[String]) -> Option<String> {
    let mut out: Vec<&str> = vec![];
    for component in components {
        match component.as_str() {
            "" | "." => {}
            ".." => {
                out.pop()?;
            }
            other => out.push(other),
        }
    }
    let joined = out.join("/");
    portable_path(&joined).ok()?;
    Some(joined)
}

/// The parts of `path`, split as the build writes them.
fn split_path(path: &str) -> Vec<String> {
    path.split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .map(str::to_string)
        .collect()
}

/// The headers a `backend.mk` exports (`EXPORTS`), as paths from the root.
pub fn export_path(directory: &str, header: &str) -> Option<String> {
    tree_path(directory, header.trim_start_matches("./"))
}

/// The object an object directory holds for a source: its name without its
/// extension, which `OBJS` lists as `$(notdir ...)`.
pub fn object_name(source: &str) -> String {
    let name = source.rsplit('/').next().unwrap_or(source);
    match name.rsplit_once('.') {
        Some((stem, _)) => stem.to_string(),
        None => name.to_string(),
    }
}

/// The directory a `mozinfo.json` was found in, which is the object
/// directory it describes.
pub fn origin(mozinfo: &str) -> String {
    match mozinfo.strip_suffix(&format!("/{MOZINFO}")) {
        Some(dir) => dir.to_string(),
        None => mozinfo.to_string(),
    }
}

/// Reads `file`, relative to `root`.
pub fn read(root: &Path, file: &str) -> Result<Backend> {
    let text = std::fs::read_to_string(root.join(file))?;
    Ok(parse(&text))
}

/// What the make fragment `text` says: its assignments, with `+=` appending
/// and `:=` replacing.
pub fn parse(text: &str) -> Backend {
    let mut out = Backend::default();
    let mut own: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut logical = String::new();
    for line in text.lines() {
        let trimmed = line.trim_end();
        let continued = trimmed.ends_with('\\');
        logical.push_str(trimmed.trim_end_matches('\\'));
        if continued {
            logical.push(' ');
            continue;
        }
        statement(&mut out, &mut own, &logical);
        logical.clear();
    }
    if !logical.is_empty() {
        statement(&mut out, &mut own, &logical);
    }
    out
}

/// `word` with every reference to a variable the fragment set replaced by
/// what it was set to; `None` when it holds a reference to anything else.
fn expand(word: &str, own: &BTreeMap<String, Vec<String>>) -> Option<String> {
    let mut out = String::new();
    let mut rest = word;
    while let Some(at) = rest.find("$(") {
        out.push_str(&rest[..at]);
        let after = &rest[at + 2..];
        let end = after.find(')')?;
        out.push_str(&own.get(&after[..end])?.join(" "));
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    (!out.contains("${")).then_some(out)
}

/// One statement of a make fragment.
fn statement(out: &mut Backend, own: &mut BTreeMap<String, Vec<String>>, line: &str) {
    let (name, operator, value) = match assignment(line) {
        Some(parts) => parts,
        None => return,
    };
    let mut items: Vec<String> = vec![];
    for word in value.split_whitespace() {
        if word == "\\" {
            continue;
        }
        match expand(word, own) {
            Some(text) => items.extend(text.split_whitespace().map(str::to_string)),
            None => items.push(word.to_string()),
        }
    }
    let own_variable = name != "srcdir";
    if own_variable {
        if operator == "=" {
            own.insert(name.to_string(), items.clone());
        } else if operator == "+=" {
            own.entry(name.to_string())
                .or_default()
                .extend(items.clone());
        }
    }
    record(out, name, operator, &items);
}

/// A statement's assignment: its variable, its operator (`:=` is a plain
/// `=`, `+=` and `?=` are kept), and its value.
fn assignment(line: &str) -> Option<(&str, &'static str, &str)> {
    let line = line.trim();
    for operator in [":=", "::=", "+=", "?=", "="] {
        let Some((name, value)) = line.split_once(operator) else {
            continue;
        };
        let name = name.trim_end();
        if name.is_empty()
            || name.contains(char::is_whitespace)
            || name.contains('/')
            || name.contains(':')
        {
            return None;
        }
        let operator = match operator {
            ":=" | "::=" => "=",
            other => other,
        };
        return Some((name, operator, value.trim()));
    }
    None
}

/// Whether a source named in a fragment is a unified translation unit the
/// build generated, rather than one of the tree's sources.
pub fn is_unified(source: &str) -> bool {
    let name = source.rsplit('/').next().unwrap_or(source);
    name.starts_with("Unified_")
}

/// What one assignment gives, recorded in `out`.
fn record(out: &mut Backend, name: &str, operator: &str, items: &[String]) {
    let append = |list: &mut Vec<String>, items: &[String]| {
        for item in items {
            if !list.contains(item) {
                list.push(item.clone());
            }
        }
    };
    let extend = |list: &mut Vec<String>, items: &[String]| list.extend_from_slice(items);
    let append_dirs = |list: &mut Vec<String>, items: &[String]| {
        for item in items {
            let dir = item.strip_prefix("-I").unwrap_or(item);
            let dir = dir.trim_end_matches('/');
            if dir.is_empty() {
                continue;
            }
            if !list.iter().any(|kept| kept == dir) {
                list.push(dir.to_string());
            }
        }
    };
    let replaces = operator == "=";
    match name {
        "srcdir" => {
            if let Some(dir) = items.first() {
                out.directory = Some(
                    dir.trim_start_matches("./")
                        .trim_end_matches('/')
                        .to_string(),
                );
            }
        }
        "CPPSRCS" | "CSRCS" | "SOURCES" => {
            let mut sources = vec![];
            let mut unified = vec![];
            for item in items {
                if is_unified(item) {
                    unified.push(item.clone());
                    continue;
                }
                sources.push(item.clone());
                let object = object_name(item);
                if !out.objects.contains(&object) {
                    out.objects.push(object);
                }
            }
            append(&mut out.sources, &sources);
            append(&mut out.unified, &unified);
        }
        "UNIFIED_CPPSRCS" | "UNIFIED_CSRCS" => append(&mut out.unified, items),
        "OBJS" => {
            if replaces {
                out.links.clear();
            }
            append(&mut out.links, items);
        }
        other if other.ends_with("_OBJS") => {
            if replaces {
                out.library_objects.clear();
            }
            append(&mut out.library_objects, items);
            append(&mut out.links, items);
        }
        "EXPORTS" => {
            if replaces {
                out.exports.clear();
            }
            append(&mut out.exports, items);
        }
        "DEFINES" => {
            if replaces {
                out.defines.clear();
            }
            extend(&mut out.defines, items);
        }
        "COMPUTED_CXXFLAGS" | "COMPUTED_CFLAGS" => {
            let (list, written) = match name {
                "COMPUTED_CXXFLAGS" => (&mut out.flags_cpp, &mut out.cpp_flags_written),
                _ => (&mut out.flags_c, &mut out.c_flags_written),
            };
            if replaces {
                list.clear();
            }
            extend(list, items);
            *written = true;
        }
        "CXXFLAGS" | "CFLAGS" if !out.cpp_flags_written && !out.c_flags_written => {
            if replaces {
                out.flags.clear();
            }
            extend(&mut out.flags, items);
        }
        "LOCAL_INCLUDES" => {
            if replaces {
                out.include_dirs.clear();
            }
            append_dirs(&mut out.include_dirs, items);
        }
        "CXX" => {
            if let Some(compiler) = items.first() {
                out.compiler = Some(compiler.clone());
            }
        }
        "REAL_LIBRARY" => {
            if let Some(library) = items.first() {
                out.library = Some(library.clone());
            }
        }
        "LIBRARY_NAME" => {
            if out.library.is_none()
                && let Some(library) = items.first()
            {
                out.library = Some(library.clone());
            }
        }
        "STATIC_LIBS" => {
            if replaces {
                out.static_libs.clear();
            }
            append(&mut out.static_libs, items);
        }
        "SHARED_LIBS" => {
            if replaces {
                out.shared_libs.clear();
            }
            append(&mut out.shared_libs, items);
        }
        "FORCE_SHARED_LIB" | "SHARED_LIBRARY" if !items.is_empty() => out.shared = true,
        "FORCE_STATIC_LIB" if !items.is_empty() => out.shared = false,
        "SIMPLE_PROGRAMS" if !items.is_empty() => out.program = true,
        _ => {}
    }
}
