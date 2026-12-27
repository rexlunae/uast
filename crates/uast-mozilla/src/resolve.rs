use crate::{MOZINFO, TreeMatch, TreeOrigin};
use std::collections::VecDeque;
use std::path::{Component, Path, PathBuf};

/// A path with `/` separators, as the build writes paths.
pub fn display(path: &Path) -> String {
    path.components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

/// Whether `value` is a relative path with only normal components.
pub(crate) fn portable_path(value: &str) -> Result<(), String> {
    if value.is_empty() || value.contains(['\\', ':', '\0']) || value.starts_with('/') {
        return Err(format!("invalid relative path: {value:?}"));
    }
    if !value
        .split('/')
        .all(|part| !part.is_empty() && part != "." && part != "..")
    {
        return Err(format!("non-canonical path: {value:?}"));
    }
    if !Path::new(value)
        .components()
        .all(|c| matches!(c, Component::Normal(_)))
    {
        return Err(format!("escaping path: {value:?}"));
    }
    Ok(())
}

/// Directories a walk of the export never reads.
pub(crate) fn skipped(name: &str) -> bool {
    name == ".git" || name == "node_modules"
}

/// `dir` and `path` joined as the build writes it, with no leading `./`, and
/// no leading `/` in `path`.
pub fn join(base: &str, path: &str) -> String {
    let path = path.strip_prefix("./").unwrap_or(path);
    if path.starts_with('/') {
        return path.trim_start_matches('/').to_string();
    }
    if base.is_empty() {
        path.to_string()
    } else {
        format!("{base}/{path}")
    }
}

/// Whether `root` is a Mozilla checkout's root: it holds `moz.configure`.
pub fn is_root(root: &Path) -> bool {
    root.join("moz.configure").is_file()
}

/// The `mozinfo.json` an export in `objdir` has: at its top, as the build
/// writes it, or under `build/`, where an export kept by hand has it.
fn mozinfo_at(objdir: &Path) -> Option<PathBuf> {
    [objdir.join(MOZINFO), objdir.join("build").join(MOZINFO)]
        .into_iter()
        .find(|path| path.is_file())
}

/// A file the export holds, relative to the source root, as a progress log
/// names it.
pub fn present(path: &Path, root: &Path) -> String {
    path.strip_prefix(root)
        .map(display)
        .unwrap_or_else(|_| display(path))
}

/// Where [`exported`](crate::exported) looks for the options of the build
/// directory `build_dir` of `root`: at the top of the object directory, as
/// the build writes it, and under `build/`, where an export kept by hand has
/// had it.
pub fn mozinfo_path(root: &Path, build_dir: &str) -> Option<String> {
    let dir = root.join(build_dir);
    [dir.join(MOZINFO), dir.join("build").join(MOZINFO)]
        .into_iter()
        .find(|path| path.is_file())
        .map(|path| present(&path, root))
}

/// Why `build_dir` of `root` holds no export to read, as reported.
pub fn no_export(root: &Path, build_dir: &str) -> String {
    format!(
        "{} holds no {MOZINFO}. This is a Mozilla (mach) build, whose configure and moz.build \
         files are Python the build evaluates: a static read of them is not the build the \
         compiler runs, so it is not translated. Export the configured build first, with `mach \
         build-backend` writing {}/{MOZINFO} and each directory's backend.mk beside it, and \
         translate again once it is there; or pass --whole-tree",
        root.join(build_dir).display(),
        build_dir.trim_end_matches('/')
    )
}

/// A target of a configured build, given with its source directory's
/// target name (`--target //xpcom/base:base`).
///
/// Each directory of the build is labelled `//<source directory>:<name>` as
/// GN labels a target; any other name for the directory's target names it.
pub fn canonical_target(label: &str) -> String {
    let Some(rest) = label.strip_prefix("//") else {
        return label.to_string();
    };
    let directory = rest
        .split_once(':')
        .map_or(rest, |(directory, _)| directory);
    format!("//{directory}:{}", crate::backend::name(directory))
}

/// Why the export `tree` (the checkout its fragments say they were built
/// from) is no export of the checkout at `root`.
pub fn other_tree(tree: &str, root: &Path) -> String {
    format!(
        "the export was built from {tree}, not from {}; an object directory is \
         one checkout's, and its fragments describe that checkout's sources. Export this \
         checkout (`mach build-backend` in it), or pass --build-dir naming one of its own",
        root.display()
    )
}

/// Whether the export in `objdir` was built from the checkout at `root`, as
/// far as a bounded look can say: `Ours` when a fragment says so, `Other`
/// when one says another tree, and `Unknown` when none read does.
pub fn exports_tree(objdir: &Path, root: &Path) -> TreeMatch {
    if mozinfo_at(objdir).is_none() {
        return TreeMatch::Other;
    }
    // A fragment of the export names the tree it was built from. The walk
    // stops at the first one that does, and at the limit otherwise: it only
    // has to tell this checkout's export from another's, and it runs before
    // the build is read.
    const FRAGMENTS: usize = 64;
    let mut pending = VecDeque::from([objdir.to_path_buf()]);
    let mut read = 0;
    while let Some(here) = pending.pop_front() {
        if read >= FRAGMENTS {
            break;
        }
        let Ok(entries) = std::fs::read_dir(&here) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                if !skipped(&name) && read < FRAGMENTS {
                    pending.push_back(path);
                }
                continue;
            }
            if name != "backend.mk" || read >= FRAGMENTS {
                continue;
            }
            read += 1;
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            if let Some(origin) = fragment_checkout_root(&text, &path, objdir) {
                return match is_same_checkout(&origin, root) {
                    true => TreeMatch::Ours,
                    false => TreeMatch::Other,
                };
            }
        }
    }
    TreeMatch::Unknown
}

/// Derives the checkout root recorded by a fragment at `fragment_path` inside
/// `objdir`: prefers an explicit `topsrcdir`, or strips the fragment's
/// relative directory within `objdir` from `srcdir`.
pub(crate) fn fragment_checkout_root(
    text: &str,
    fragment_path: &Path,
    objdir: &Path,
) -> Option<TreeOrigin> {
    let mut topsrcdir = None;
    let mut srcdir = None;
    for line in text.lines() {
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        match name.trim() {
            "topsrcdir" | "TOPSRCDIR" if topsrcdir.is_none() => {
                let v = value.trim();
                if !v.is_empty() {
                    topsrcdir = Some(v);
                }
            }
            "srcdir" if srcdir.is_none() => {
                let v = value.trim();
                if !v.is_empty() {
                    srcdir = Some(v);
                }
            }
            _ => {}
        }
    }
    if let Some(top) = topsrcdir {
        return Some(TreeOrigin::Root(PathBuf::from(top)));
    }
    let srcdir = srcdir?;
    let fragment_dir = fragment_path
        .parent()
        .and_then(|p| p.strip_prefix(objdir).ok())
        .unwrap_or(Path::new(""));
    let mut base = PathBuf::from(srcdir);
    let rel_parts: Vec<_> = fragment_dir
        .components()
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s),
            _ => None,
        })
        .collect();
    if rel_parts.is_empty() {
        return Some(TreeOrigin::Root(base));
    }
    let base_parts: Vec<_> = base
        .components()
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s),
            _ => None,
        })
        .collect();
    if base_parts.len() >= rel_parts.len()
        && base_parts[base_parts.len() - rel_parts.len()..] == rel_parts[..]
    {
        for _ in 0..rel_parts.len() {
            base.pop();
        }
        return Some(TreeOrigin::Root(base));
    }
    Some(TreeOrigin::Subdir(base))
}

/// Canonicalizes `path`, or its nearest existing ancestor plus the remaining
/// components, so symlinked path prefixes such as macOS's `/var` ->
/// `/private/var` resolve consistently even when the target does not exist.
pub fn resolve_existing_prefix(path: &Path) -> PathBuf {
    if let Ok(real) = std::fs::canonicalize(path) {
        return real;
    }
    let mut ancestor = path;
    let mut tail = Vec::new();
    while let Some(comp) = ancestor.components().next_back() {
        match comp {
            Component::Normal(name) => tail.push(Component::Normal(name)),
            Component::ParentDir => tail.push(Component::ParentDir),
            Component::CurDir => {}
            Component::RootDir | Component::Prefix(_) => break,
        }
        let Some(parent) = ancestor.parent() else {
            break;
        };
        ancestor = parent;
        if let Ok(mut real) = std::fs::canonicalize(ancestor) {
            for part in tail.into_iter().rev() {
                match part {
                    Component::Normal(name) => real.push(name),
                    Component::ParentDir => {
                        real.pop();
                    }
                    _ => {}
                }
            }
            return real;
        }
    }
    path.to_path_buf()
}

/// Whether `origin` (derived from a fragment) names `root`, resolving
/// symlinked prefixes above the checkout without following symlinks inside it.
pub fn is_same_checkout(origin: &TreeOrigin, root: &Path) -> bool {
    let root_real = resolve_existing_prefix(root);
    match origin {
        TreeOrigin::Root(checkout) => resolve_existing_prefix(checkout) == root_real,
        TreeOrigin::Subdir(path) => {
            // Walk lexical prefixes from `path` upward and require a prefix
            // that itself resolves to `root_real` (without the prefix leaf
            // being an inward symlink from another checkout) and no `..`
            // components in the remaining suffix.
            let mut prefix: &Path = path;
            let mut saw_parent_dir = false;
            loop {
                if !saw_parent_dir {
                    let is_link = std::fs::symlink_metadata(prefix)
                        .map(|m| m.file_type().is_symlink())
                        .unwrap_or(false);
                    if prefix == root || (!is_link && resolve_existing_prefix(prefix) == root_real)
                    {
                        return true;
                    }
                }
                if matches!(prefix.components().next_back(), Some(Component::ParentDir)) {
                    saw_parent_dir = true;
                }
                let Some(parent) = prefix.parent() else {
                    break;
                };
                if parent == prefix {
                    break;
                }
                prefix = parent;
            }
            false
        }
    }
}
