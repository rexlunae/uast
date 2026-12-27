use crate::BuildError;
use crate::paths::normalize_lexically;
use std::path::{Component, Path, PathBuf};

/// Resolves every existing prefix of `path` through symbolic links,
/// appending the parts that do not exist yet as written.
pub fn resolve_existing_prefix(path: &Path) -> PathBuf {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(path)
    };
    let normalized = normalize_lexically(&absolute);
    let mut existing = normalized.clone();
    let mut suffix: Vec<std::ffi::OsString> = Vec::new();
    loop {
        if let Ok(canonical) = std::fs::canonicalize(&existing) {
            let mut resolved = canonical;
            for part in suffix.iter().rev() {
                resolved.push(part);
            }
            return normalize_lexically(&resolved);
        }
        let Some(name) = existing.file_name().map(|name| name.to_os_string()) else {
            break;
        };
        suffix.push(name);
        if !existing.pop() {
            break;
        }
    }
    normalized
}

/// Whether the tool may run `compiler` to ask it what it predefines.
///
/// A compiler the tree supplies is a program the project would be running,
/// so it is refused unless the path is outside the tree the build names.
/// Both paths are resolved through symlinks first, so a link cannot hide
/// either one. A bare program name with no directory is looked up on
/// `PATH` and is not supplied by the tree.
pub fn probe_may_run(compiler: &Path, tree: &Path) -> Result<(), BuildError> {
    if compiler.as_os_str().is_empty() {
        return Err(BuildError::new("a build names an empty compiler path"));
    }
    if !compiler.is_absolute()
        && let mut components = compiler.components()
        && matches!(components.next(), Some(Component::Normal(_)))
        && components.next().is_none()
    {
        return Ok(());
    }
    let compiler = resolve_existing_prefix(compiler);
    let tree = resolve_existing_prefix(tree);
    if compiler.starts_with(&tree) {
        return Err(BuildError::new(format!(
            "{} is inside the tree being translated; a build may name a compiler, but this \
             tool does not run a program the project supplies",
            compiler.display()
        )));
    }
    Ok(())
}

/// The path a compiler token names when run in `directory`, or `None` for
/// a bare program name looked up on `PATH`.
pub fn compiler_path(token: &str, directory: &Path) -> Option<PathBuf> {
    if token.is_empty() {
        return None;
    }
    let path = Path::new(token);
    if path.is_absolute() {
        return Some(normalize_lexically(path));
    }
    if token.contains('/') || token.contains('\\') {
        let absolute_directory = if directory.is_absolute() {
            directory.to_path_buf()
        } else {
            std::env::current_dir()
                .unwrap_or_else(|_| PathBuf::from("."))
                .join(directory)
        };
        return Some(normalize_lexically(&absolute_directory.join(path)));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{compiler_path, probe_may_run};
    use std::path::Path;

    #[test]
    fn probe_refuses_compilers_inside_the_tree_and_allows_path_names() {
        let root = std::env::temp_dir().join(format!("uast-build-probe-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let tools = root.join("tools");
        std::fs::create_dir_all(&tools).unwrap();
        std::fs::write(tools.join("evil-cc"), "#!/bin/sh\n").unwrap();
        assert!(
            probe_may_run(&tools.join("evil-cc"), &root)
                .unwrap_err()
                .message()
                .contains("inside the tree")
        );
        assert!(probe_may_run(Path::new("/usr/bin/cc"), &root).is_ok());
        assert!(probe_may_run(Path::new("cc"), &root).is_ok());
        assert_eq!(compiler_path("cc", Path::new("/work")), None);
        assert_eq!(
            compiler_path("./tools/evil-cc", Path::new("/work")),
            Some(Path::new("/work/tools/evil-cc").to_path_buf())
        );
        std::fs::remove_dir_all(&root).unwrap();
    }
}
