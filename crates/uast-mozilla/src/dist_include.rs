use crate::backend;
use std::path::{Path, PathBuf};

/// One entry of the `dist_include` install manifest: a header the build
/// exports into `dist/include`, and the source it is installed from when the
/// manifest names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestEntry {
    /// The header's source path, as the manifest writes it.
    pub source: Option<String>,
    /// Where the header is installed under `dist/include`.
    pub destination: String,
}

/// The `dist_include` install manifest an export in `build_dir` holds, if
/// any.
pub fn locate(root: &Path, build_dir: &str) -> Option<PathBuf> {
    let build = root.join(build_dir);
    [
        build.join("dist/include/_build_manifests/install/dist_include"),
        build.join("_build_manifests/install/dist_include"),
        build.join("dist/include/_build_manifests/install"),
        build.join("dist_include"),
    ]
    .into_iter()
    .find(|path| path.is_file())
}

/// The entries of the `dist_include` install manifest of `root`'s export in
/// `build_dir`.
pub fn read(root: &Path, build_dir: &str) -> Vec<ManifestEntry> {
    let Some(path) = locate(root, build_dir) else {
        return vec![];
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return vec![];
    };
    let mut entries: Vec<ManifestEntry> = vec![];
    for line in text.lines() {
        let Some(entry) = ManifestEntry::parse(line) else {
            continue;
        };
        if !entries.iter().any(|kept| kept == &entry) {
            entries.push(entry);
        }
    }
    entries
}

impl ManifestEntry {
    /// The entry a line of an install manifest writes, if any.
    fn parse(line: &str) -> Option<Self> {
        let line = line.split('#').next().unwrap_or_default().trim();
        if line.is_empty() {
            return None;
        }
        for separator in [" -> ", " => ", "\t", " = ", ":"] {
            if let Some((left, right)) = line.split_once(separator) {
                let left = left.trim();
                let right = right.trim();
                if left.is_empty() || right.is_empty() {
                    continue;
                }
                return Some(Self {
                    source: Some(left.to_string()),
                    destination: right.to_string(),
                });
            }
        }
        let mut parts = line.split_whitespace();
        let first = parts.next()?;
        if let Some(second) = parts.next() {
            return Some(Self {
                source: Some(first.to_string()),
                destination: second.to_string(),
            });
        }
        Some(Self {
            source: None,
            destination: first.to_string(),
        })
    }
}

/// The source paths the manifest entries name or resolve to, relative to
/// `root`. A destination-only entry is found among `modules`, the source
/// directories the export's fragments describe.
pub fn resolve(root: &Path, build_dir: &str, modules: &[String]) -> Vec<String> {
    let mut sources = vec![];
    for entry in read(root, build_dir) {
        let found = entry.source.as_deref().and_then(|source| {
            if let Ok(relative) = Path::new(source).strip_prefix(root) {
                return Some(crate::resolve::display(relative));
            }
            backend::tree_path("", source)
        });
        let found = found.or_else(|| find_destination(root, &entry.destination, modules));
        if let Some(path) = found
            && root.join(&path).is_file()
            && !sources.contains(&path)
        {
            sources.push(path);
        }
    }
    sources
}

/// Find the source of a destination-only manifest entry among the described
/// source directories.
fn find_destination(root: &Path, destination: &str, modules: &[String]) -> Option<String> {
    let basename = destination.rsplit('/').next().unwrap_or(destination);
    let mut candidates = vec![];
    if let Some(path) = backend::tree_path("", destination) {
        candidates.push(path);
    }
    for module in modules {
        if let Some(path) = backend::export_path(module, destination) {
            candidates.push(path);
        }
        if let Some(path) = backend::export_path(module, basename) {
            candidates.push(path);
        }
    }
    candidates
        .into_iter()
        .find(|path| root.join(path).is_file())
}

#[cfg(test)]
mod tests {
    use super::{locate, read, resolve};
    use std::path::Path;

    #[test]
    fn a_manifest_resolves_headers_to_their_sources() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("out/obj/dist/include/_build_manifests/install"))
            .unwrap();
        std::fs::create_dir_all(root.join("xpcom/base")).unwrap();
        std::fs::write(root.join("xpcom/base/nsIFoo.h"), "").unwrap();
        std::fs::write(
            root.join("out/obj/dist/include/_build_manifests/install/dist_include"),
            "xpcom/base/nsIFoo.h -> nsIFoo.h\nmozilla/nsIBar.h\n",
        )
        .unwrap();
        assert!(locate(root, "out/obj").is_some());
        let entries = read(root, "out/obj");
        assert_eq!(entries[0].source.as_deref(), Some("xpcom/base/nsIFoo.h"));
        assert_eq!(entries[0].destination, "nsIFoo.h");
        let modules = vec!["xpcom/base".to_string()];
        assert_eq!(resolve(root, "out/obj", &modules), ["xpcom/base/nsIFoo.h"]);
    }

    #[test]
    fn a_manifest_line_with_whitespace_is_read() {
        let dir = tempfile::tempdir().unwrap();
        let root: &Path = dir.path();
        std::fs::create_dir_all(root.join("out/obj/dist/include")).unwrap();
        std::fs::write(root.join("out/obj/dist_include"), "a/Foo.h Foo.h\n").unwrap();
        let entries = read(root, "out/obj");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].source.as_deref(), Some("a/Foo.h"));
        assert_eq!(entries[0].destination, "Foo.h");
    }
}
