use crate::{BuildFile, BuildSystem};
use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};

/// Directories that hold a version control system's own records.
const VCS_DIRECTORIES: [&str; 4] = [".git", ".hg", ".svn", ".jj"];

/// Every build file under `root`, of every build system, sorted by path.
///
/// Walks the whole tree without following symbolic links, skipping only
/// version control directories. A tree commonly holds more than one build
/// system (Chromium has GN beside vendored CMake, Make and Bazel files), so
/// nothing is filtered by system; [`build_systems`] summarizes the result.
pub fn discover(root: &Path) -> io::Result<Vec<BuildFile>> {
    let mut found = Vec::new();
    let mut pending = vec![PathBuf::new()];
    while let Some(relative) = pending.pop() {
        for entry in std::fs::read_dir(root.join(&relative))? {
            let entry = entry?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            let file_type = entry.file_type()?;
            if file_type.is_dir() {
                if !VCS_DIRECTORIES.contains(&name) {
                    pending.push(relative.join(name));
                }
            } else if let Some(system) = BuildSystem::of_file_name(name) {
                found.push(BuildFile {
                    path: relative.join(name),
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
    files.iter().map(|file| file.system).collect()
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
        ] {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }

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
}
