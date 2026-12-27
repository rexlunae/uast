use super::command::forced_includes;
use super::invocation;
use super::probe::probe_command;
use super::probe::probe_may_run;
use super::{UnitLanguage, Units, is_included, is_unit};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use uast_build::{BuildGraph, BuildSystem, PlatformNames, Target, TargetKind, Toolchain};

/// The compiler past any wrapper, and the command's own options in their
/// order with the placeholders filled.
#[test]
fn the_compiler_and_its_options_are_found_past_wrappers() {
    let mut target = Target::new(TargetKind::SourceSet, "");
    target.defines = vec!["A=1".into()];
    target.cflags = vec!["-m64".into()];
    target.cflags_c = vec!["-std=c11".into()];
    target.cflags_cc = vec!["-std=c++20".into()];
    target.asmflags = vec!["-DASM".into()];
    let run = |command: &str, language| invocation(command, &target, language).ok();
    let owned = |compiler: &str, flags: &[&str]| {
        Some((
            compiler.to_string(),
            flags.iter().map(|f| f.to_string()).collect::<Vec<_>>(),
        ))
    };
    assert_eq!(
        run(
            "\"../../third_party/llvm-build/Release+Asserts/bin/clang++\" -MMD -MF {{output}}.d \
             {{defines}} {{include_dirs}} {{cflags}} {{cflags_cc}} -c {{source}} -o {{output}}",
            UnitLanguage::Cpp
        ),
        owned(
            "../../third_party/llvm-build/Release+Asserts/bin/clang++",
            &["-DA=1", "-m64", "-std=c++20"]
        )
    );
    assert_eq!(
        run(
            "ccache gcc-13 {{cflags}}{{cflags_c}} -c {{source}}",
            UnitLanguage::C
        ),
        owned("gcc-13", &["-m64", "-std=c11"])
    );
    let mut with_includes = Target::new(TargetKind::SourceSet, "");
    with_includes.include_dirs = vec!["api".into()];
    with_includes.cflags = vec!["-Ioverride".into()];
    let root = Path::new("/src");
    assert_eq!(
        super::command::invocation_in(
            "clang++ {{include_dirs}} {{cflags}} -c {{source}}",
            &with_includes,
            UnitLanguage::Cpp,
            Some(root)
        )
        .unwrap()
        .1,
        ["-I/src/api", "-Ioverride"]
    );
    assert_eq!(
        run(
            "clang-18 --target=armv7-linux-gnueabihf {{defines}} {{cflags}} {{asmflags}} \
             -c {{source}} && touch {{output}}",
            UnitLanguage::Assembly
        ),
        owned(
            "clang-18",
            &["--target=armv7-linux-gnueabihf", "-DA=1", "-DASM"]
        )
    );
    assert_eq!(
        run("clang++-18 -c {{source}}", UnitLanguage::Cpp),
        owned("clang++-18", &[])
    );
    assert_eq!(run("clang- -c x", UnitLanguage::C), None);
    assert_eq!(run("python3 wrapper.py --flag", UnitLanguage::C), None);
    assert_eq!(
        run(
            "gcc {{defines}} -c {{source}} -o {{output}} 2> {{output}}.log >out.txt 2>&1 < /dev/null",
            UnitLanguage::C
        ),
        owned("gcc", &["-DA=1"])
    );
    assert_eq!(
        run("clang @{{output}}.rsp -c {{source}}", UnitLanguage::C),
        None
    );
}

#[test]
fn units_and_included_files() {
    assert!(is_unit("a/b.cc") && is_unit("a.c") && is_unit("x.CPP") && is_unit("y.C"));
    assert!(!is_unit("a.h") && is_included("a.h") && is_included("list.inc") && is_included("t.H"));
}

/// A tree of `files`, with a build graph whose one target compiles `unit`
/// with the compiler command `command`.
fn tree(files: &[(&str, &str)], command: &str, unit: &str) -> (tempfile::TempDir, Arc<BuildGraph>) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for (path, text) in files {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let target = Target::new(TargetKind::SourceSet, "//tc:host");
    let mut target = target;
    target.sources = vec![unit.into()];
    let mut targets = BTreeMap::new();
    targets.insert("//pkg:pkg".to_string(), target);
    let mut toolchains = BTreeMap::new();
    toolchains.insert(
        "//tc:host".to_string(),
        Toolchain {
            c: Some(command.into()),
            cxx: Some(command.into()),
            asm: None,
        },
    );
    let graph = BuildGraph {
        system: BuildSystem::Gn,
        build_dir: "out/Default".into(),
        targets,
        default_targets: vec!["//pkg:pkg".into()],
        toolchains,
        platforms: PlatformNames::default(),
        configured: None,
        unknown: vec![],
    };
    std::fs::create_dir_all(root.join("out/Default")).unwrap();
    (dir, Arc::new(graph))
}

fn with_target(graph: &Arc<BuildGraph>, configure: impl FnOnce(&mut Target)) -> Arc<BuildGraph> {
    let mut targets = graph.targets.clone();
    configure(targets.get_mut("//pkg:pkg").unwrap());
    Arc::new(BuildGraph {
        targets,
        ..(**graph).clone()
    })
}

#[test]
fn a_forced_include_is_read_before_the_source() {
    let (dir, graph) = tree(
        &[
            (
                "config/mozconfig.h",
                "#define MOZ_WIDGET_GTK 3\n#define MOZ_ENABLED\n",
            ),
            (
                "pkg/Widget.cpp",
                "#ifdef MOZ_ENABLED\nint enabled() { return MOZ_WIDGET_GTK; }\n#else\nint disabled() { return 0; }\n#endif\n",
            ),
        ],
        "clang++ -I{{include_dirs}} {{cflags}} -include mozconfig.h -c {{source}}",
        "pkg/Widget.cpp",
    );
    let graph = with_target(&graph, |target| {
        target.include_dirs = vec!["config".into()];
    });
    let root = dir.path().canonicalize().unwrap();
    let mut units = Units::new(&root, graph);
    let unit = units.preprocess("pkg/Widget.cpp").unwrap();
    assert!(unit.text.contains("int enabled()"));
    assert!(!unit.text.contains("int disabled()"));
    assert!(
        units.read().contains("config/mozconfig.h"),
        "{:?}",
        units.read()
    );
}

#[test]
fn two_forced_includes_the_tree_holds_are_both_read() {
    let (dir, graph) = tree(
        &[
            ("config/first.h", "#define FIRST 1\n"),
            ("config/second.h", "#define SECOND 2\n"),
            (
                "pkg/Both.cpp",
                "#if FIRST == 1 && SECOND == 2\nint both() { return 4; }\n#else\nint neither() { return 0; }\n#endif\n",
            ),
        ],
        "clang++ -I{{include_dirs}} {{cflags}} -include first.h -include second.h -c {{source}}",
        "pkg/Both.cpp",
    );
    let graph = with_target(&graph, |target| {
        target.include_dirs = vec!["config".into()];
    });
    let root = dir.path().canonicalize().unwrap();
    let mut units = Units::new(&root, graph);
    let unit = units.preprocess("pkg/Both.cpp").unwrap();
    assert!(unit.text.contains("int both()"), "{}", unit.text);
    assert!(!unit.text.contains("int neither()"), "{}", unit.text);
}

#[test]
fn a_guarded_forced_include_the_compiler_cannot_see_still_declares() {
    let (dir, graph) = tree(
        &[
            (
                "pkg/settings.h",
                "#ifndef SETTINGS_H\n#define SETTINGS_H\n#define MODE 7\n#endif\n",
            ),
            (
                "pkg/Guarded.cpp",
                "#ifdef MODE\nint declared() { return MODE; }\n#else\nint undeclared() { return 0; }\n#endif\n",
            ),
        ],
        "clang++ {{cflags}} -include settings.h -c {{source}}",
        "pkg/Guarded.cpp",
    );
    let root = dir.path().canonicalize().unwrap();
    let mut units = Units::new(&root, graph);
    let unit = units.preprocess("pkg/Guarded.cpp").unwrap();
    assert!(unit.text.contains("int declared()"), "{}", unit.text);
    assert!(!unit.text.contains("int undeclared()"), "{}", unit.text);
}

#[test]
fn a_platform_forced_include_survives_a_tree_only_one() {
    let dir = tempfile::tempdir().unwrap();
    let build = dir.path().join("build");
    std::fs::create_dir_all(&build).unwrap();
    let flags: Vec<String> = ["-include", "stdint.h", "-include", "settings.h"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let probed = probe_command(Path::new("clang++"), &flags, "c++", &build)
        .or_else(|_| probe_command(Path::new("g++"), &flags, "c++", &build))
        .unwrap();
    assert!(probed.output.status.success());
    assert!(
        !probed.flags.iter().any(|i| i == "settings.h"),
        "{:?}",
        probed.flags
    );
    assert!(
        probed.flags.iter().any(|i| i == "stdint.h"),
        "{:?}",
        probed.flags
    );
    assert_eq!(probed.dropped, ["settings.h"]);
}

#[test]
fn a_missing_absolute_forced_include_does_not_stop_the_probe() {
    let dir = tempfile::tempdir().unwrap();
    let build = dir.path().join("build");
    std::fs::create_dir_all(&build).unwrap();
    let flags: Vec<String> = ["-include", "/opt/sdk/missing-settings.h"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let probed = probe_command(Path::new("clang++"), &flags, "c++", &build)
        .or_else(|_| probe_command(Path::new("g++"), &flags, "c++", &build))
        .unwrap();
    assert!(probed.output.status.success());
    assert!(probed.flags.is_empty(), "{:?}", probed.flags);
    assert_eq!(probed.dropped, ["/opt/sdk/missing-settings.h"]);
}

#[test]
fn a_forced_include_is_met_in_any_spelling() {
    let flags = |words: &[&str]| words.iter().map(|w| w.to_string()).collect::<Vec<_>>();
    assert_eq!(
        forced_includes(&flags(&[
            "-include",
            "a.h",
            "-includeb.h",
            "--include",
            "c.h"
        ])),
        ["a.h", "b.h", "c.h"]
    );
}

#[test]
fn a_compiler_the_tree_supplies_is_not_run() {
    let tree = Path::new("/src/project");
    assert!(probe_may_run(Path::new("/src/project/tools/clang++"), tree).is_err());
    assert!(probe_may_run(Path::new("/src/project"), tree).is_err());
    assert!(probe_may_run(Path::new("/usr/bin/clang++"), tree).is_ok());
    assert!(probe_may_run(Path::new("/src/project-other/clang"), tree).is_ok());
}

#[cfg(unix)]
#[test]
fn a_compiler_under_a_symlinked_checkout_is_still_refused() {
    let dir = tempfile::tempdir().unwrap();
    let real_parent = dir.path().join("private");
    let root = real_parent.join("project");
    std::fs::create_dir_all(root.join("out")).unwrap();
    let link_parent = dir.path().join("var");
    std::os::unix::fs::symlink(&real_parent, &link_parent).unwrap();
    let compiler = link_parent.join("project/out/tools/clang++");
    assert!(probe_may_run(&compiler, &root).is_err());
}

fn source_graph(unit: &str) -> Arc<BuildGraph> {
    let mut target = Target::new(TargetKind::SourceSet, "//tc:host");
    target.sources = vec![unit.into()];
    target.include_dirs = vec![".".into()];
    let mut targets = BTreeMap::new();
    targets.insert("//pkg:pkg".to_string(), target);
    Arc::new(BuildGraph {
        system: BuildSystem::Gn,
        build_dir: "out/Default".into(),
        targets,
        default_targets: vec!["//pkg:pkg".into()],
        toolchains: BTreeMap::new(),
        platforms: PlatformNames::default(),
        configured: None,
        unknown: vec![],
    })
}

#[cfg(unix)]
#[test]
fn probe_refuses_flags_that_load_or_run_checkout_code() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let build = dir.path().join("build");
    std::fs::create_dir_all(&build).unwrap();
    let marker = dir.path().join("ran");
    let compiler = dir.path().join("fake-clang++");
    std::fs::write(
        &compiler,
        format!("#!/bin/sh\ntouch '{}'\nexit 0\n", marker.display()),
    )
    .unwrap();
    let mut permissions = std::fs::metadata(&compiler).unwrap().permissions();
    permissions.set_mode(0o755);
    std::fs::set_permissions(&compiler, permissions).unwrap();
    let cases: Vec<(Vec<&str>, &str)> = vec![
        (vec!["-fplugin=/checkout/plugin.so"], "-fplugin"),
        (vec!["-Xclang", "-load"], "-load"),
        (vec!["-B/checkout/tools"], "-B"),
        (vec!["-B", "/checkout/tools"], "-B"),
        (vec!["@/tmp/review_exec.rsp"], "response file"),
        (vec!["-include", "@/tmp/review_exec.rsp"], "response file"),
        (vec!["--config=/checkout/args"], "--config"),
    ];
    for (flags, needle) in cases {
        let flags: Vec<String> = flags.into_iter().map(str::to_string).collect();
        let error = match probe_command(&compiler, &flags, "c++", &build) {
            Ok(_) => panic!("a flag that loads or runs code must be refused: {flags:?}"),
            Err(error) => error,
        };
        assert!(
            !marker.exists(),
            "the compiler ran for {flags:?}: {error:#}"
        );
        assert!(format!("{error:#}").contains(needle), "{error:#}");
    }
}

#[test]
fn finite_math_only_reaches_the_probe_and_the_preprocessor() {
    let source = "#ifdef __FINITE_MATH_ONLY__\n\
                  #if __FINITE_MATH_ONLY__\n\
                  int finite_only() { return 1; }\n\
                  #else\n\
                  int not_finite_only() { return 0; }\n\
                  #endif\n\
                  #else\n\
                  int undefined_finite() { return 0; }\n\
                  #endif\n";
    for flag in ["-ffinite-math-only", "-ffast-math"] {
        let (dir, graph) = tree(
            &[("pkg/Math.c", source)],
            "gcc -I{{include_dirs}} {{cflags}} -c {{source}}",
            "pkg/Math.c",
        );
        let graph = with_target(&graph, |target| {
            target.cflags = vec![flag.into()];
        });
        let root = dir.path().canonicalize().unwrap();
        let mut units = Units::new(&root, graph);
        let unit = units.preprocess("pkg/Math.c").unwrap();
        assert!(
            unit.text.contains("int finite_only()"),
            "{flag}: {}",
            unit.text
        );
        assert!(
            !unit.text.contains("int not_finite_only()"),
            "{flag}: {}",
            unit.text
        );
        assert!(
            !unit.text.contains("int undefined_finite()"),
            "{flag}: {}",
            unit.text
        );
    }
}

#[test]
fn an_absolute_include_outside_the_root_is_not_read() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    let root = base.join("root");
    std::fs::create_dir_all(root.join("pkg")).unwrap();
    let outside = base.join("absolute-secret.h");
    std::fs::write(&outside, "#define SECRET_ABS 1\n").unwrap();
    let source = format!(
        "#include \"{}\"\n#ifdef SECRET_ABS\nint leaked() {{ return 1; }}\n#else\nint kept() {{ return 0; }}\n#endif\n",
        outside.display()
    );
    std::fs::write(root.join("pkg/main.c"), source).unwrap();
    let mut units = Units::new(&root, source_graph("pkg/main.c"));
    let unit = units.preprocess("pkg/main.c").unwrap();
    assert!(unit.text.contains("int kept()"), "{}", unit.text);
    assert!(!unit.text.contains("int leaked()"), "{}", unit.text);
    assert!(
        !units.read().iter().any(|path| path.contains("secret.h")),
        "{:?}",
        units.read()
    );
}

#[test]
fn an_absolute_include_inside_the_root_is_read() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    let root = base.join("root");
    std::fs::create_dir_all(root.join("config")).unwrap();
    let header = root.join("config/in-tree.h");
    std::fs::write(&header, "#define IN_TREE 1\nchar where[] = __FILE__;\n").unwrap();
    let source = format!(
        "#include \"{}\"\n#ifdef IN_TREE\nint included() {{ return IN_TREE; }}\n#else\nint missing() {{ return 0; }}\n#endif\n",
        header.display()
    );
    std::fs::write(root.join("main.c"), source).unwrap();
    let mut units = Units::new(&root, source_graph("main.c"));
    let unit = units.preprocess("main.c").unwrap();
    assert!(unit.text.contains("int included()"), "{}", unit.text);
    assert!(!unit.text.contains("int missing()"), "{}", unit.text);
    assert!(
        unit.text.contains(&format!("\"{}\"", header.display())),
        "{}",
        unit.text
    );
    assert!(
        units.read().contains("config/in-tree.h"),
        "{:?}",
        units.read()
    );
}

#[test]
fn a_pragma_once_header_included_relative_and_absolute_expands_once() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    let root = base.join("root");
    std::fs::create_dir_all(root.join("pkg")).unwrap();
    let header = root.join("pkg/shared.h");
    std::fs::write(
        &header,
        "#pragma once\nint shared_fn(int x) { return x + 1; }\n",
    )
    .unwrap();
    let source = format!(
        "#include \"pkg/shared.h\"\n#include \"{}\"\nint caller(void) {{ return shared_fn(1); }}\n",
        header.display()
    );
    std::fs::write(root.join("main.c"), source).unwrap();
    let mut units = Units::new(&root, source_graph("main.c"));
    let unit = units.preprocess("main.c").unwrap();
    assert_eq!(
        unit.text.matches("int shared_fn(").count(),
        1,
        "{}",
        unit.text
    );
    assert!(units.read().contains("pkg/shared.h"), "{:?}", units.read());
}

#[test]
fn a_parent_escaping_include_is_not_read() {
    let dir = tempfile::tempdir().unwrap();
    let base = dir.path().canonicalize().unwrap();
    let root = base.join("root");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(base.join("relative-secret.h"), "#define SECRET_REL 1\n").unwrap();
    std::fs::write(
        root.join("main.c"),
        "#include \"../relative-secret.h\"\n#ifdef SECRET_REL\nint leaked() { return 1; }\n#else\nint kept() { return 0; }\n#endif\n",
    )
    .unwrap();
    let mut units = Units::new(&root, source_graph("main.c"));
    let unit = units.preprocess("main.c").unwrap();
    assert!(unit.text.contains("int kept()"), "{}", unit.text);
    assert!(!unit.text.contains("int leaked()"), "{}", unit.text);
    assert!(
        !units.read().iter().any(|path| path.contains("secret.h")),
        "{:?}",
        units.read()
    );
}
