//! One program's translations for several platforms merge into one crate:
//! what every platform writes alike is kept once, and what differs is kept
//! for each platform under `#[cfg(...)]`.
use std::{fs, path::Path, process::Command};
use uast_core::{Emitted, MappingError, NodeType, SourceLanguage, Tree, structural};
use uast_rustgen::{CSource, CrateMerge, RustTarget};
use uast_treesitter::{KindMapper, group, parse_with};

/// Keeps every grammar kind, as the C frontend expects.
struct Lossless;
impl KindMapper for Lossless {
    fn map(&self, node: tree_sitter::Node<'_>, _: &str) -> Result<Emitted, MappingError> {
        if node.parent().is_none() {
            structural(NodeType::MODULE, vec![])
        } else {
            group(node.kind())
        }
    }
}

fn parse(source: &str) -> Tree {
    let dialect: SourceLanguage = "code:c".parse().expect("dialect");
    parse_with(tree_sitter_c::LANGUAGE.into(), &dialect, &Lossless, source).expect("parses")
}

fn compile(source: &str) -> uast_rustgen::RustCrate {
    let tree = parse(source);
    let mut files = vec![CSource {
        path: "main.c",
        source,
        tree: &tree,
    }];
    uast_rustgen::compile_c_set_crate(files.as_mut_slice(), "merged").unwrap()
}

fn target(os: &str, arch: &str) -> RustTarget {
    RustTarget {
        os: os.into(),
        arch: arch.into(),
    }
}

#[test]
fn platforms_translations_merge_under_cfg() {
    let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
    let other_arch = if arch == "x86_64" {
        "aarch64"
    } else {
        "x86_64"
    };
    let other_os = if os == "windows" { "linux" } else { "windows" };
    let targets = vec![
        target(os, arch),
        target(os, other_arch),
        target(other_os, arch),
    ];
    let host = "int width(void) { return 3; }\nint shared(void) { return 4; }\n\
                int main(void) { return width() + shared(); }\n";
    let other_processor = "int width(void) { return 5; }\nint only_there(void) { return 1; }\n\
                           int shared(void) { return 4; }\n\
                           int main(void) { return width() + shared(); }\n";
    let mut merge = CrateMerge::new(targets.clone()).unwrap();
    merge.add(0, compile(host)).unwrap();
    merge.add(1, compile(other_processor)).unwrap();
    merge.add(2, compile(host)).unwrap();
    let tree = merge.finish().unwrap().tree().unwrap();
    let files = uast_rustgen::render_crate(&tree).unwrap();
    let main = &files.iter().find(|(p, _)| p == "src/main.rs").unwrap().1;
    let squeezed: String = main.split_whitespace().collect();
    // Alike on the processor whatever the system, so named by processor.
    assert!(
        squeezed.contains(&format!("#[cfg(target_arch=\"{arch}\")]fnwidth")),
        "{main}"
    );
    assert!(
        squeezed.contains(&format!("#[cfg(target_arch=\"{other_arch}\")]fnwidth")),
        "{main}"
    );
    assert!(
        squeezed.contains(&format!("#[cfg(target_arch=\"{other_arch}\")]fnonly_there")),
        "{main}"
    );
    // Kept once, with no condition.
    assert_eq!(main.matches("fn shared").count(), 1, "{main}");
    assert_eq!(main.matches("cfg").count(), 3, "{main}");
    // Built here, the host's code is the code that runs.
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("uast-rustgen-platform-merge");
    let _ = fs::remove_dir_all(&dir);
    for (path, contents) in &files {
        let file = dir.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        let contents = if path == "Cargo.toml" {
            format!("{contents}\n[workspace]\n")
        } else {
            contents.clone()
        };
        fs::write(file, contents).unwrap();
    }
    let status = Command::new(env!("CARGO"))
        .args(["run", "--quiet", "--offline", "--manifest-path"])
        .arg(dir.join("Cargo.toml"))
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(7));
}

/// A predicate names whole systems where every processor of one is chosen,
/// and a system's processors where only some are.
#[test]
fn a_condition_names_systems_or_processors_as_fewest_words_do() {
    let targets = vec![
        target("linux", "x86_64"),
        target("linux", "aarch64"),
        target("android", "aarch64"),
        target("android", "arm"),
    ];
    let with = |body: &str| format!("int width(void) {{ return {body}; }}\n");
    let mut merge = CrateMerge::new(targets).unwrap();
    merge.add(0, compile(&with("1"))).unwrap();
    merge.add(1, compile(&with("1"))).unwrap();
    merge.add(2, compile(&with("2"))).unwrap();
    merge.add(3, compile(&with("3"))).unwrap();
    let tree = merge.finish().unwrap().tree().unwrap();
    let files = uast_rustgen::render_crate(&tree).unwrap();
    let lib = &files.iter().find(|(p, _)| p == "src/lib.rs").unwrap().1;
    let squeezed: String = lib.split_whitespace().collect();
    for condition in [
        "#[cfg(target_os=\"linux\")]",
        "#[cfg(all(target_os=\"android\",target_arch=\"aarch64\"))]",
        "#[cfg(target_arch=\"arm\")]",
    ] {
        assert!(squeezed.contains(condition), "no {condition} in:\n{lib}");
    }
}

#[test]
fn every_platform_has_to_be_added_and_be_one_cfg_can_name() {
    let error = CrateMerge::new(vec![target("linux", "mips"), target("linux", "mips")])
        .unwrap_err()
        .to_string();
    assert!(error.contains("cannot tell apart"), "{error}");
    let mut merge =
        CrateMerge::new(vec![target("linux", "x86_64"), target("macos", "aarch64")]).unwrap();
    merge
        .add(0, compile("int f(void) { return 0; }\n"))
        .unwrap();
    let error = merge.finish().unwrap_err().to_string();
    assert!(
        error.contains("no crate was added for macos/aarch64"),
        "{error}"
    );
}
