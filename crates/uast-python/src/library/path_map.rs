use crate::library::path_module::normpath;
use std::io;

/// Where the paths a script sees are on the machine: each virtual
/// directory stands for a real one, and the longest virtual directory that
/// holds a path decides where it is. A path no virtual directory holds is
/// where it says, unless the map is [`confined`](Self::confined): then it is
/// nowhere, and using it is an error naming it.
///
/// A build step's script can so see the tree it was written for (the
/// source root, and the build directory inside it) while its files are
/// elsewhere: the sources in one place, what it writes in another, and
/// files another step wrote in a third. Its relative paths, and any it
/// writes into its output, stay as they were.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct PathMap {
    /// (virtual, real, read-only) triples, the directories absolute and
    /// normalized.
    roots: Vec<(String, String, bool)>,
    /// Whether a path outside every virtual directory is refused.
    confined: bool,
}

impl PathMap {
    /// A map that leaves every path where it is.
    pub fn new() -> Self {
        Self::default()
    }

    /// The map with the virtual directory `virtual_dir` standing for the
    /// real `real_dir`. Both should be absolute. A later pair for the same
    /// virtual directory replaces an earlier one.
    pub fn with(self, virtual_dir: &str, real_dir: &str) -> Self {
        self.with_access(virtual_dir, real_dir, false)
    }

    /// The map with the virtual directory `virtual_dir` standing for the
    /// real `real_dir`, read-only: nothing beneath it is written, made,
    /// removed, renamed or has its mode or times changed, unless a
    /// virtual directory nested deeper in it is writable (the longest
    /// directory decides, as it decides where a path is). A step's sources
    /// are given so.
    pub fn with_read_only(self, virtual_dir: &str, real_dir: &str) -> Self {
        self.with_access(virtual_dir, real_dir, true)
    }

    fn with_access(mut self, virtual_dir: &str, real_dir: &str, read_only: bool) -> Self {
        let virtual_dir = normpath(virtual_dir);
        let real_dir = normpath(real_dir);
        self.roots.retain(|(v, _, _)| *v != virtual_dir);
        self.roots.push((virtual_dir, real_dir, read_only));
        self
    }

    /// Whether the virtual path `path` is beneath a read-only virtual
    /// directory, by the longest one that holds it.
    pub fn is_read_only(&self, path: &str) -> bool {
        let path = normpath(path);
        self.roots
            .iter()
            .filter(|(virtual_dir, _, _)| rest(virtual_dir, &path).is_some())
            .max_by_key(|(virtual_dir, _, _)| virtual_dir.len())
            .is_some_and(|(_, _, read_only)| *read_only)
    }

    /// The map refusing every path no virtual directory holds, so that a
    /// step reads and writes only what it was placed among: a build script
    /// confines its steps to the sources, its own output directory, and
    /// the output directories of the packages it depends on. The system's
    /// temporary directory then needs a virtual directory of its own.
    pub fn confined(mut self) -> Self {
        self.confined = true;
        self
    }

    /// Whether the map refuses paths outside its virtual directories.
    pub fn is_confined(&self) -> bool {
        self.confined
    }

    /// Where the absolute virtual path `path` is on the machine: an error
    /// naming it when the map is confined and no virtual directory holds it.
    pub fn resolve(&self, path: &str) -> io::Result<String> {
        match self.lookup(path) {
            Some(real) => Ok(real),
            None if self.confined => Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!(
                    "{} is outside every directory the step was given",
                    normpath(path)
                ),
            )),
            None => Ok(normpath(path)),
        }
    }

    /// Where the absolute virtual path `path` is on the machine, when a
    /// virtual directory holds it.
    pub fn lookup(&self, path: &str) -> Option<String> {
        let path = normpath(path);
        longest(self.roots.iter().map(|(v, r, _)| (v, r)), &path)
    }

    /// Where the absolute virtual path `path` is on the machine, whether or
    /// not the map is confined.
    pub fn real(&self, path: &str) -> String {
        self.lookup(path).unwrap_or_else(|| normpath(path))
    }

    /// Whether a virtual directory lies beneath the virtual path `path`
    /// (not at it): then `path` is a directory, whatever is at it on the
    /// machine, for the virtual tree to reach the directory beneath.
    pub fn holds_beneath(&self, path: &str) -> bool {
        !self.names_beneath(path).is_empty()
    }

    /// The names in the virtual directory `path` that lead to virtual
    /// directories beneath it, sorted: `out` in `/src` when `/src/out/Release`
    /// is a virtual directory.
    pub fn names_beneath(&self, path: &str) -> Vec<String> {
        let path = normpath(path);
        let mut names: Vec<String> = self
            .roots
            .iter()
            .filter_map(|(virtual_dir, _, _)| rest(&path, virtual_dir))
            .filter_map(|below| below.split('/').next())
            .filter(|name| !name.is_empty())
            .map(str::to_string)
            .collect();
        names.sort();
        names.dedup();
        names
    }

    /// The real directories the map places virtual ones in, each with
    /// whether it is read-only.
    pub fn real_dirs(&self) -> impl Iterator<Item = (&str, bool)> {
        self.roots
            .iter()
            .map(|(_, real, read_only)| (real.as_str(), *read_only))
    }

    /// The virtual path of the real absolute path `path`, when a real
    /// directory of the map holds it: the inverse of [`real`](Self::real),
    /// for paths the machine gives back (a link's target).
    pub fn virtual_of(&self, path: &str) -> Option<String> {
        let path = normpath(path);
        longest(self.roots.iter().map(|(v, r, _)| (r, v)), &path)
    }
}

/// `path` moved from the longest `from` directory that holds it to its
/// `to`.
fn longest<'a>(
    pairs: impl Iterator<Item = (&'a String, &'a String)>,
    path: &str,
) -> Option<String> {
    pairs
        .filter_map(|(from, to)| rest(from, path).map(|rest| (from.len(), to, rest)))
        .max_by_key(|(length, _, _)| *length)
        .map(|(_, to, rest)| {
            if rest.is_empty() {
                to.clone()
            } else if to.ends_with('/') {
                format!("{to}{rest}")
            } else {
                format!("{to}/{rest}")
            }
        })
}

/// What follows the directory `dir` in `path`, when `dir` holds it (or is
/// it): whole names only, so `/a/bc` is not in `/a/b`.
fn rest<'a>(dir: &str, path: &'a str) -> Option<&'a str> {
    let after = path.strip_prefix(dir)?;
    if after.is_empty() {
        Some("")
    } else if dir.ends_with('/') {
        Some(after)
    } else {
        after.strip_prefix('/')
    }
}

#[cfg(test)]
mod tests {
    use super::PathMap;

    #[test]
    fn the_longest_virtual_directory_decides() {
        let map = PathMap::new()
            .with("/src", "/home/me/chromium")
            .with("/src/out/Release", "/tmp/out")
            .with("/src/out/Release/gen/base", "/tmp/base-out/gen/base");
        assert_eq!(map.real("/src/base/a.h"), "/home/me/chromium/base/a.h");
        assert_eq!(map.real("/src/out/Release/gen/x.h"), "/tmp/out/gen/x.h");
        assert_eq!(
            map.real("/src/out/Release/gen/base/b.h"),
            "/tmp/base-out/gen/base/b.h"
        );
        assert_eq!(map.real("/src/out/Release"), "/tmp/out");
        assert_eq!(
            map.real("/src/out/Release/../../base/c.h"),
            "/home/me/chromium/base/c.h"
        );
        assert_eq!(map.real("/srcs/x"), "/srcs/x");
        assert_eq!(map.real("/usr/bin/env"), "/usr/bin/env");
        assert_eq!(map.lookup("/usr/bin/env"), None);
    }

    #[test]
    fn real_paths_map_back() {
        let map = PathMap::new()
            .with("/src", "/home/me/chromium")
            .with("/src/out/Release", "/tmp/out");
        assert_eq!(
            map.virtual_of("/tmp/out/gen/x.h").as_deref(),
            Some("/src/out/Release/gen/x.h")
        );
        assert_eq!(
            map.virtual_of("/home/me/chromium/a").as_deref(),
            Some("/src/a")
        );
        assert_eq!(map.virtual_of("/etc/passwd"), None);
    }

    #[test]
    fn the_directories_above_a_virtual_one_lead_to_it() {
        let map = PathMap::new()
            .with("/src", "/a")
            .with("/src/out/Release", "/b")
            .with("/tmp", "/c");
        assert_eq!(map.names_beneath("/src"), ["out"]);
        assert_eq!(map.names_beneath("/src/out"), ["Release"]);
        assert_eq!(map.names_beneath("/"), ["src", "tmp"]);
        assert!(map.names_beneath("/src/out/Release").is_empty());
        assert!(map.holds_beneath("/src/out"));
        assert!(!map.holds_beneath("/src/base"));
    }

    #[test]
    fn the_longest_directory_decides_whether_a_path_is_read_only() {
        let map = PathMap::new()
            .with_read_only("/src", "/a")
            .with("/src/out/Release", "/b");
        assert!(map.is_read_only("/src/base/x.h"));
        assert!(map.is_read_only("/src"));
        assert!(map.is_read_only("/src/out"));
        assert!(!map.is_read_only("/src/out/Release/gen/x.h"));
        assert!(!map.is_read_only("/elsewhere"));
    }

    #[test]
    fn a_confined_map_refuses_what_it_does_not_hold() {
        let map = PathMap::new().with("/src", "/home/me/chromium");
        assert_eq!(map.resolve("/etc/passwd").unwrap(), "/etc/passwd");
        let map = map.confined();
        assert_eq!(map.resolve("/src/a").unwrap(), "/home/me/chromium/a");
        let refused = map.resolve("/etc/../etc/passwd").unwrap_err();
        assert_eq!(refused.kind(), std::io::ErrorKind::PermissionDenied);
        assert_eq!(
            refused.to_string(),
            "/etc/passwd is outside every directory the step was given"
        );
        assert!(map.resolve("/src/../etc").is_err());
    }

    #[test]
    fn a_root_may_be_the_whole_machine() {
        let map = PathMap::new().with("/", "/sandbox");
        assert_eq!(map.real("/a/b"), "/sandbox/a/b");
        assert_eq!(map.real("/"), "/sandbox");
    }
}
