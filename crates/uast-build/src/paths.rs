use std::path::{Component, Path, PathBuf};

/// A path with `.` removed and `..` folded lexically, without touching the
/// filesystem.
pub fn normalize_lexically(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
            Component::RootDir => normalized.push(Path::new("/")),
            Component::CurDir => {}
            Component::ParentDir => {
                if normalized.file_name().is_some() {
                    normalized.pop();
                } else if !normalized.has_root() {
                    normalized.push("..");
                }
            }
            Component::Normal(part) => normalized.push(part),
        }
    }
    normalized
}

/// `path` as an absolute path, relative paths joined to the current
/// directory and folded lexically.
pub fn lexical_absolute(path: &Path) -> PathBuf {
    if path.is_absolute() {
        normalize_lexically(path)
    } else {
        let current = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        normalize_lexically(&current.join(path))
    }
}

/// `path` resolved against `base` when relative, then folded lexically.
pub fn absolute_from(base: &Path, path: impl AsRef<Path>) -> PathBuf {
    let path = path.as_ref();
    if path.is_absolute() {
        normalize_lexically(path)
    } else {
        normalize_lexically(&base.join(path))
    }
}

/// Writes an absolute `path` as the build graph does: relative to `root`
/// with `/` separators when inside it, absolute otherwise.
pub fn graph_path(root: &Path, path: impl AsRef<Path>) -> String {
    let root = lexical_absolute(root);
    let path = lexical_absolute(path.as_ref());
    match path.strip_prefix(&root) {
        Ok(relative) => relative.to_string_lossy().replace('\\', "/"),
        Err(_) => path.to_string_lossy().replace('\\', "/"),
    }
}

/// Resolves `name` against `base` (itself relative to `root` when not
/// absolute) and writes it as the build graph does relative to `root`.
pub fn graph_location(root: &Path, base: &Path, name: &str) -> String {
    if name.is_empty() {
        return String::new();
    }
    let root_abs = lexical_absolute(root);
    let base_abs = if base.is_absolute() {
        normalize_lexically(base)
    } else {
        normalize_lexically(&root_abs.join(base))
    };
    let resolved = absolute_from(&base_abs, Path::new(name));
    graph_path(&root_abs, &resolved)
}

#[cfg(test)]
mod tests {
    use super::{graph_location, normalize_lexically};
    use std::path::{Path, PathBuf};

    #[test]
    fn lexical_normalization_and_graph_locations() {
        assert_eq!(
            normalize_lexically(Path::new("a/./b/../c")),
            PathBuf::from("a/c")
        );
        let root = Path::new("/work/project");
        assert_eq!(
            graph_location(root, Path::new(""), "src/../main.c"),
            "main.c"
        );
        assert_eq!(
            graph_location(root, Path::new("sub"), "include/../inc"),
            "sub/inc"
        );
        assert_eq!(
            graph_location(root, Path::new(""), "/work/project/src/a.c"),
            "src/a.c"
        );
        assert_eq!(
            graph_location(root, Path::new(""), "/usr/include"),
            "/usr/include"
        );
    }
}
