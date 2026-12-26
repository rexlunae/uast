use crate::{BuildFile, BuildSystem};
use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};

/// Directories that hold a version control system's own records.
const VCS_DIRECTORIES: [&str; 4] = [".git", ".hg", ".svn", ".jj"];

/// Files a build tool writes into the directory it builds in: GN's
/// arguments, CMake's cache, and Ninja's records of what it ran.
const OUTPUT_MARKERS: [&str; 4] = ["args.gn", "CMakeCache.txt", ".ninja_log", ".ninja_deps"];

/// Whether `dir` is where a build was configured or run, so what is in it
/// (`build.ninja`, `Makefile`s, CMake's own files) was written by a build
/// tool and not by the project.
fn build_output(dir: &Path) -> bool {
    OUTPUT_MARKERS
        .iter()
        .any(|marker| std::fs::symlink_metadata(dir.join(marker)).is_ok_and(|m| m.is_file()))
}

/// Every build file under `root`, of every build system, sorted by path.
///
/// Walks the whole tree without following symbolic links, skipping
/// version control directories and the directories builds were configured
/// or run in (a GN `out/Default`, a CMake build directory), whose build
/// files a build tool wrote. A tree commonly holds more than one build
/// system (Chromium has GN beside vendored CMake, Make and Bazel files), so
/// nothing is filtered by system; [`build_systems`] summarizes the result.
pub fn discover(root: &Path) -> io::Result<Vec<BuildFile>> {
    let mut found = Vec::new();
    let mut pending = vec![PathBuf::new()];
    while let Some(relative) = pending.pop() {
        for entry in std::fs::read_dir(root.join(&relative))? {
            let entry = entry?;
            let name = entry.file_name();
            let file_type = entry.file_type()?;
            if file_type.is_dir() {
                // Any name, UTF-8 or not, can hold build files.
                if !VCS_DIRECTORIES.iter().any(|vcs| name == *vcs)
                    && !build_output(&root.join(&relative).join(&name))
                {
                    pending.push(relative.join(&name));
                }
            } else if file_type.is_file()
                && let Some(system) = name.to_str().and_then(BuildSystem::of_file_name)
            {
                // Only regular files: a link may name a file outside the tree.
                found.push(BuildFile {
                    path: relative.join(&name),
                    system,
                });
            }
        }
    }
    found.sort();
    Ok(found)
}

/// The build systems `files` belong to, each once.
pub fn build_systems(files: &[BuildFile]) -> BTreeSet<BuildSystem> {
    files.iter().map(|file| file.system.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::{build_systems, discover};
    use crate::BuildSystem;
    use std::path::PathBuf;

    #[test]
    fn finds_every_build_system_in_a_tree() {
        let root = std::env::temp_dir().join(format!("uast-build-discover-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (path, text) in [
            ("BUILD.gn", ""),
            (".gn", ""),
            ("build/config.gni", ""),
            ("third_party/zlib/CMakeLists.txt", ""),
            ("third_party/zlib/Makefile", ""),
            ("third_party/abseil/BUILD.bazel", ""),
            ("tools/rust/Cargo.toml", ""),
            ("base/main.cc", ""),
            (".git/config", ""),
            // What builds wrote: a GN build directory and a CMake one.
            ("out/Default/args.gn", ""),
            ("out/Default/build.ninja", ""),
            ("out/Default/obj/base/BUILD.gn", ""),
            ("third_party/zlib/build/CMakeCache.txt", ""),
            ("third_party/zlib/build/Makefile", ""),
        ] {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        // A link named like a build file is not one of the tree's.
        #[cfg(unix)]
        std::os::unix::fs::symlink(root.join("base/main.cc"), root.join("base/BUILD.gn")).unwrap();

        let files = discover(&root).unwrap();
        let paths: Vec<PathBuf> = files.iter().map(|file| file.path.clone()).collect();
        assert_eq!(
            paths,
            [
                ".gn",
                "BUILD.gn",
                "build/config.gni",
                "third_party/abseil/BUILD.bazel",
                "third_party/zlib/CMakeLists.txt",
                "third_party/zlib/Makefile",
                "tools/rust/Cargo.toml",
            ]
            .map(PathBuf::from)
        );
        assert_eq!(
            build_systems(&files).into_iter().collect::<Vec<_>>(),
            [
                BuildSystem::Gn,
                BuildSystem::Make,
                BuildSystem::CMake,
                BuildSystem::Bazel,
                BuildSystem::Cargo,
            ]
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn directories_with_any_name_are_searched() {
        use std::os::unix::ffi::OsStrExt;
        let root = std::env::temp_dir().join(format!("uast-build-bytes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join(std::ffi::OsStr::from_bytes(b"vendor-\xff"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("BUILD.gn"), "").unwrap();
        let files = discover(&root).unwrap();
        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(files.len(), 1);
        assert!(files[0].path.ends_with("BUILD.gn"));
    }
}
