use crate::library::path_module::normpath;

/// Where the paths a script sees are on the machine: each virtual
/// directory stands for a real one, and the longest virtual directory that
/// holds a path decides where it is. A path no virtual directory holds is
/// where it says.
///
/// A build step's script can so see the tree it was written for (the
/// source root, and the build directory inside it) while its files are
/// elsewhere: the sources in one place, what it writes in another, and
/// files another step wrote in a third. Its relative paths, and any it
/// writes into its output, stay as they were.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct PathMap {
    /// (virtual, real) pairs, both absolute and normalized.
    roots: Vec<(String, String)>,
}

impl PathMap {
    /// A map that leaves every path where it is.
    pub fn new() -> Self {
        Self::default()
    }

    /// The map with the virtual directory `virtual_dir` standing for the
    /// real `real_dir`. Both should be absolute. A later pair for the same
    /// virtual directory replaces an earlier one.
    pub fn with(mut self, virtual_dir: &str, real_dir: &str) -> Self {
        let virtual_dir = normpath(virtual_dir);
        let real_dir = normpath(real_dir);
        self.roots.retain(|(v, _)| *v != virtual_dir);
        self.roots.push((virtual_dir, real_dir));
        self
    }

    /// Where the absolute virtual path `path` is on the machine, when a
    /// virtual directory holds it.
    pub fn lookup(&self, path: &str) -> Option<String> {
        let path = normpath(path);
        longest(self.roots.iter().map(|(v, r)| (v, r)), &path)
    }

    /// Where the absolute virtual path `path` is on the machine.
    pub fn real(&self, path: &str) -> String {
        self.lookup(path).unwrap_or_else(|| normpath(path))
    }

    /// The virtual path of the real absolute path `path`, when a real
    /// directory of the map holds it: the inverse of [`real`](Self::real),
    /// for paths the machine gives back (a link's target).
    pub fn virtual_of(&self, path: &str) -> Option<String> {
        let path = normpath(path);
        longest(self.roots.iter().map(|(v, r)| (r, v)), &path)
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
    fn a_root_may_be_the_whole_machine() {
        let map = PathMap::new().with("/", "/sandbox");
        assert_eq!(map.real("/a/b"), "/sandbox/a/b");
        assert_eq!(map.real("/"), "/sandbox");
    }
}
