//! One program's translations for several platforms merge into one crate:
//! what every platform writes alike is kept once, and what differs is kept
//! for each platform under `#[cfg(...)]`.
use std::{fs, path::Path, process::Command};
use uast_core::{Emitted, MappingError, NodeType, SourceLanguage, Tree, structural};
use uast_rustgen::{
    CSource, CargoFeature, CrateMerge, FileContent, RustCrate, RustTarget, TargetArch, TargetOs,
};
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
        constants: &[],
    }];
    uast_rustgen::compile_c_set_crate(files.as_mut_slice(), "merged").unwrap()
}

fn target(os: &str, arch: &str) -> RustTarget {
    RustTarget::new(TargetOs::new(os).unwrap(), TargetArch::new(arch).unwrap())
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

/// A build system's own names for platforms are not Rust's, and are
/// refused where a target is made.
#[test]
fn only_rusts_names_for_platforms_are_targets() {
    assert!(TargetOs::new("mac").is_err());
    assert!(TargetOs::new("win").is_err());
    assert!(TargetArch::new("x64").is_err());
    assert!(TargetArch::new("arm64").is_err());
    assert!(TargetOs::new("macos").is_ok());
    assert!(TargetArch::new("aarch64").is_ok());
}

/// A crate that cannot be merged is refused whole and can be offered
/// again; the merge is as it was.
#[test]
fn a_refused_crate_leaves_the_merge_as_it_was() {
    let mut merge =
        CrateMerge::new(vec![target("linux", "x86_64"), target("macos", "aarch64")]).unwrap();
    merge
        .add(0, compile("int f(void) { return 0; }\n"))
        .unwrap();
    // Early: a file the first platform's crate does not have.
    let mut extra = compile("int f(void) { return 1; }\n");
    extra
        .files
        .push(("extra.txt".into(), FileContent::Text("x".into())));
    assert!(merge.add(1, extra).is_err());
    // Late: a file that is Rust for one platform and text for the other.
    let mut text = compile("int f(void) { return 1; }\n");
    let lib = text
        .files
        .iter_mut()
        .find(|(p, _)| p == "src/lib.rs")
        .unwrap();
    lib.1 = FileContent::Text("not Rust".into());
    assert!(merge.add(1, text).is_err());
    // Neither counted: the platform can still be added, and must be.
    assert!(merge.add(1, compile("int f(void) { return 1; }\n")).is_ok());
    assert!(merge.finish().is_ok());
}

/// An item only some platforms have keeps its place among the items around
/// it on those platforms.
#[test]
fn items_keep_their_place_among_their_platforms_items() {
    let mut merge =
        CrateMerge::new(vec![target("linux", "x86_64"), target("macos", "aarch64")]).unwrap();
    merge
        .add(
            0,
            compile("int a(void) { return 0; }\nint z(void) { return 0; }\n"),
        )
        .unwrap();
    merge
        .add(
            1,
            compile(
                "int a(void) { return 0; }\nint m(void) { return 0; }\nint z(void) { return 0; }\n",
            ),
        )
        .unwrap();
    let tree = merge.finish().unwrap().tree().unwrap();
    let files = uast_rustgen::render_crate(&tree).unwrap();
    let lib = &files.iter().find(|(p, _)| p == "src/lib.rs").unwrap().1;
    let (a, m, z) = (
        lib.find("fn a").unwrap(),
        lib.find("fn m").unwrap(),
        lib.find("fn z").unwrap(),
    );
    assert!(a < m && m < z, "{lib}");
}

/// Manifests are merged table by table: one key in two tables is two keys,
/// and two values for one key are refused.
#[test]
fn manifests_merge_table_by_table() {
    let manifest = |text: &str| {
        let mut krate: RustCrate = compile("int f(void) { return 0; }\n");
        let file = krate
            .files
            .iter_mut()
            .find(|(p, _)| p == "Cargo.toml")
            .unwrap();
        file.1 = FileContent::Text(text.into());
        krate
    };
    let merged = |a: &str, b: &str| {
        let mut merge =
            CrateMerge::new(vec![target("linux", "x86_64"), target("macos", "aarch64")]).unwrap();
        merge.add(0, manifest(a)).unwrap();
        merge.add(1, manifest(b)).unwrap();
        merge.finish().map(|krate| {
            match &krate
                .files
                .iter()
                .find(|(p, _)| p == "Cargo.toml")
                .unwrap()
                .1
            {
                FileContent::Text(text) => text.parse::<toml::Table>().unwrap(),
                FileContent::Rust(_) => unreachable!(),
            }
        })
    };
    let table = merged(
        "[package]\nname = \"merged\"\n[build-dependencies]\nbar = \"1\"\n",
        "[package]\nname = \"merged\"\n[dependencies]\nbar = \"1\"\nwide = \"1.7\"\n",
    )
    .unwrap();
    assert_eq!(table["build-dependencies"]["bar"].as_str(), Some("1"));
    assert_eq!(table["dependencies"]["bar"].as_str(), Some("1"));
    assert_eq!(table["dependencies"]["wide"].as_str(), Some("1.7"));
    let error = merged(
        "[dependencies]\nbar = \"1\"\n",
        "[dependencies]\nbar = \"2\"\n",
    )
    .unwrap_err()
    .to_string();
    assert!(error.contains("dependencies.bar"), "{error}");
}

/// A comment at the end of a file needs no item after it.
/// Comments after a file's last item belong to no item and are kept at the
/// end, once each, with no `cfg` (which a comment cannot take); the merged
/// file still renders and parses.
#[test]
fn a_file_may_end_with_a_comment() {
    let with_comments = |comments: &[&str]| {
        let mut krate = compile("int f(void) { return 0; }\n");
        let file = krate
            .files
            .iter_mut()
            .find(|(p, _)| p == "src/lib.rs")
            .unwrap();
        if let FileContent::Rust(syntax) = &mut file.1 {
            for comment in comments {
                syntax
                    .children
                    .push(uast_rustgen::RustSyntax::leaf("line_comment", *comment));
            }
        }
        krate
    };
    let merged = |first: &[&str], second: &[&str]| {
        let mut merge =
            CrateMerge::new(vec![target("linux", "x86_64"), target("macos", "aarch64")]).unwrap();
        merge.add(0, with_comments(first)).unwrap();
        merge.add(1, with_comments(second)).unwrap();
        let tree = merge.finish().unwrap().tree().unwrap();
        let files = uast_rustgen::render_crate(&tree).unwrap();
        files
            .into_iter()
            .find(|(p, _)| p == "src/lib.rs")
            .unwrap()
            .1
    };
    let alike = merged(&["// the end"], &["// the end"]);
    assert_eq!(alike.matches("// the end").count(), 1, "{alike}");
    assert!(alike.trim_end().ends_with("// the end"), "{alike}");
    assert!(!alike.contains("cfg"), "{alike}");

    // A comment both tails hold is kept once, though the tails differ.
    let differing = merged(&["// one", "// both"], &["// two", "// both"]);
    for comment in ["// one", "// both", "// two"] {
        assert_eq!(differing.matches(comment).count(), 1, "{differing}");
    }
    let last_item = differing.rfind('}').unwrap();
    assert!(!differing[last_item..].contains("cfg"), "{differing}");
    assert!(differing.find("// one").unwrap() > last_item, "{differing}");
}

/// ChromeOS is `target_os = "linux"` to Rust, so it is told apart from
/// Linux by the crate's `chromeos` feature: its code is built with the
/// feature on, and Linux's with it off.
#[test]
fn a_feature_tells_apart_platforms_rust_names_alike() {
    let arch = std::env::consts::ARCH;
    let chromeos = RustTarget::new(
        TargetOs::new("linux").unwrap(),
        TargetArch::new(arch).unwrap(),
    )
    .with_feature(CargoFeature::new("chromeos").unwrap());
    let targets = vec![target("linux", arch), chromeos, target("windows", arch)];
    let program = |width: u8| {
        format!("int width(void) {{ return {width}; }}\nint main(void) {{ return width(); }}\n")
    };
    let mut merge = CrateMerge::new(targets).unwrap();
    merge.add(0, compile(&program(3))).unwrap();
    merge.add(1, compile(&program(5))).unwrap();
    merge.add(2, compile(&program(3))).unwrap();
    let tree = merge.finish().unwrap().tree().unwrap();
    let files = uast_rustgen::render_crate(&tree).unwrap();
    let main = &files.iter().find(|(p, _)| p == "src/main.rs").unwrap().1;
    let squeezed: String = main.split_whitespace().collect();
    for condition in [
        "#[cfg(all(target_os=\"linux\",feature=\"chromeos\"))]",
        "#[cfg(any(all(target_os=\"linux\",not(feature=\"chromeos\")),target_os=\"windows\"))]",
    ] {
        assert!(squeezed.contains(condition), "no {condition} in:\n{main}");
    }
    let manifest = &files.iter().find(|(p, _)| p == "Cargo.toml").unwrap().1;
    let manifest: toml::Table = manifest.parse().unwrap();
    assert_eq!(
        manifest["features"]["chromeos"],
        toml::Value::Array(vec![]),
        "{manifest}"
    );
    if std::env::consts::OS != "linux" {
        return;
    }
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("uast-rustgen-platform-feature");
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
    let run = |features: &[&str]| {
        Command::new(env!("CARGO"))
            .args(["run", "--quiet", "--offline", "--manifest-path"])
            .arg(dir.join("Cargo.toml"))
            .args(features)
            .status()
            .unwrap()
            .code()
    };
    assert_eq!(run(&[]), Some(3));
    assert_eq!(run(&["--features", "chromeos"]), Some(5));
    assert_eq!(run(&["--all-features"]), Some(5));
}

/// Cargo can turn on any features together, so one system is told apart
/// by one feature only, and `default`, which is on unless turned off,
/// selects nothing.
#[test]
fn a_system_takes_one_feature_and_not_default() {
    let featured = |arch: &str, feature: &str| {
        RustTarget::new(
            TargetOs::new("linux").unwrap(),
            TargetArch::new(arch).unwrap(),
        )
        .with_feature(CargoFeature::new(feature).unwrap())
    };
    let error = CrateMerge::new(vec![
        target("linux", "x86_64"),
        featured("x86_64", "chromeos"),
        featured("aarch64", "other"),
    ])
    .unwrap_err()
    .to_string();
    assert!(error.contains("two features"), "{error}");
    assert!(
        CrateMerge::new(vec![
            target("linux", "x86_64"),
            featured("x86_64", "chromeos"),
            featured("aarch64", "chromeos"),
        ])
        .is_ok()
    );
    let error = CargoFeature::new("default").unwrap_err().to_string();
    assert!(error.contains("default"), "{error}");
    assert!(CargoFeature::new("-x").is_err());
}
