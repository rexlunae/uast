use std::path::{Path, PathBuf};
use uast_build::{CompiledLanguage, lexical_absolute, normalize_lexically};

/// A GN-style label for a CMake target: `//dir:name`, with `//:name` at
/// the root.
pub(crate) fn label(dir: &Path, name: &str) -> String {
    let directory = directory_string(dir);
    if directory.is_empty() {
        format!("//:{name}")
    } else {
        format!("//{directory}:{name}")
    }
}

/// A relative directory written with `/` separators.
pub(crate) fn directory_string(dir: &Path) -> String {
    dir.components()
        .filter_map(|component| match component {
            std::path::Component::Normal(part) => Some(part.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// The directory `absolute` lies in relative to `root`, or the empty
/// directory when it is outside the tree.
pub(crate) fn relative_directory(root: &Path, absolute: &Path) -> PathBuf {
    let root = lexical_absolute(root);
    let absolute = normalize_lexically(absolute);
    absolute
        .strip_prefix(&root)
        .map(Path::to_path_buf)
        .unwrap_or_default()
}

/// The one path inside a generator expression, when it names one this
/// loader can read, or `None` for an install-only or computed expression.
pub(crate) fn strip_generator_expression(value: &str) -> Option<String> {
    if !value.starts_with("$<") {
        return Some(value.to_string());
    }
    if let Some(rest) = value.strip_prefix("$<BUILD_INTERFACE:")
        && let Some(inner) = rest.strip_suffix('>')
    {
        return Some(inner.to_string());
    }
    None
}

/// Whether a source item is a header.
pub(crate) fn is_header_source(value: &str) -> bool {
    CompiledLanguage::is_header(Path::new(value))
}

/// Adds `value` to `list` when it is not already there.
pub(crate) fn push_unique(list: &mut Vec<String>, value: String) {
    if !list.contains(&value) {
        list.push(value);
    }
}

/// Parses a CMake boolean variable value.
pub(crate) fn is_truthy(value: &str) -> bool {
    matches!(
        value.to_ascii_uppercase().as_str(),
        "1" | "ON" | "TRUE" | "YES" | "Y" | "IGNORE"
    ) || (!value.is_empty()
        && !matches!(
            value.to_ascii_uppercase().as_str(),
            "0" | "OFF" | "FALSE" | "NO" | "N" | "NOTFOUND"
        )
        && !value.ends_with("-NOTFOUND"))
}
