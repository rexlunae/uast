use crate::declared::{Declared, declared};
use crate::resolve::{display, portable_path};
use anyhow::{Context, Result};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::Path;

/// The `moz.build` files of a tree, by directory.
#[derive(Debug, Clone, Default)]
pub struct Read {
    /// Every directory read, by its path from the root (empty for the root),
    /// each with what its `moz.build` declares.
    pub directories: BTreeMap<String, Declared>,
    /// The `DIRS` that name a directory holding no `moz.build`.
    pub missing: Vec<String>,
    /// The `DIRS` that lead out of the tree, or are not relative paths.
    pub outside: Vec<String>,
}

impl Read {
    /// How many targets the read names, and how many sources.
    pub fn counts(&self) -> (usize, usize) {
        let targets = self.directories.values().map(|d| d.targets.len()).sum();
        let sources = self.directories.values().map(|d| d.sources.len()).sum();
        (targets, sources)
    }

    /// The build's own modules the files import, once each.
    pub fn needs(&self) -> BTreeSet<&str> {
        self.directories
            .values()
            .flat_map(|d| d.needs.iter().map(String::as_str))
            .collect()
    }

    /// The directories whose build has to run to be known.
    pub fn needs_python(&self) -> usize {
        self.directories
            .values()
            .filter(|d| d.needs_python())
            .count()
    }

    /// The sort of thing the build is, for a progress log: its directories,
    /// targets and sources, and what would still have to be run.
    pub fn summary(&self) -> String {
        let (targets, sources) = self.counts();
        let cpp: usize = self.directories.values().map(|d| d.cpp).sum();
        let mut out = format!(
            "{} directories read, {targets} targets and {sources} sources named ({cpp} C and C++)",
            self.directories.len()
        );
        let needs = self.needs();
        if !needs.is_empty() {
            out.push_str(&format!(
                "; {} import the build's Python ({})",
                self.needs_python(),
                needs.into_iter().collect::<Vec<_>>().join(", ")
            ));
        }
        if !self.missing.is_empty() {
            out.push_str(&format!("; {} DIRS hold no moz.build", self.missing.len()));
        }
        if !self.outside.is_empty() {
            out.push_str(&format!(
                "; {} DIRS lead out of the tree",
                self.outside.len()
            ));
        }
        out
    }
}

/// Reads the root's `moz.build` and every one its `DIRS` reach, in turn.
pub fn read(root: &Path) -> Result<Read> {
    let mut out = Read::default();
    let mut pending = VecDeque::from([String::new()]);
    let mut seen = BTreeSet::new();
    while let Some(directory) = pending.pop_front() {
        if !seen.insert(directory.clone()) {
            continue;
        }
        let file = if directory.is_empty() {
            root.join("moz.build")
        } else {
            root.join(&directory).join("moz.build")
        };
        let text = match std::fs::read_to_string(&file) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                out.missing.push(
                    file.strip_prefix(root)
                        .map(display)
                        .unwrap_or_else(|_| display(&file)),
                );
                continue;
            }
            Err(error) => {
                return Err(error).with_context(|| format!("read {}", file.display()));
            }
        };
        let declared = declared(&directory, &text);
        for dir in &declared.dirs {
            match portable_path(dir) {
                Ok(()) => pending.push_back(dir.clone()),
                Err(_) => out.outside.push(if directory.is_empty() {
                    dir.clone()
                } else {
                    format!("{directory}: {dir}")
                }),
            }
        }
        out.directories.insert(directory, declared);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::read;
    use crate::resolve::is_root;

    #[test]
    fn a_tree_is_read_through_its_dirs() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("moz.configure"), b"").unwrap();
        std::fs::write(
            root.join("moz.build"),
            "DIRS += [\"toolkit\", \"missing\"]\n",
        )
        .unwrap();
        std::fs::create_dir_all(root.join("toolkit/library")).unwrap();
        std::fs::write(root.join("toolkit/moz.build"), "DIRS += [\"library\"]\n").unwrap();
        std::fs::write(
            root.join("toolkit/library/moz.build"),
            "SOURCES += [\"Global.cpp\"]\nLibrary(\"xul\")\n",
        )
        .unwrap();
        let read = read(root).unwrap();
        assert_eq!(read.directories.len(), 3);
        assert!(read.outside.is_empty());
        assert_eq!(read.missing, ["missing/moz.build"]);
        let library = &read.directories["toolkit/library"];
        assert_eq!(library.sources, ["toolkit/library/Global.cpp"]);
        assert!(library.targets.contains_key("xul"));
        assert_eq!(read.counts(), (1, 1));
        assert!(is_root(root));
    }

    #[test]
    fn a_dir_leading_out_of_the_tree_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("moz.build"), "DIRS += [\"../outside\"]\n").unwrap();
        let read = read(root).unwrap();
        assert_eq!(read.outside.len(), 1);
        assert_eq!(read.directories.len(), 1);
    }
}
