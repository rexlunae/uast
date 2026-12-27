//! The Mozilla (mach) build loader: an export's options, backend fragments,
//! global configured flags and `dist_include` manifest, and its refusals.
use std::path::Path;
use uast_build::{BuildLoader, BuildSelection, BuildSystem};
use uast_core::NullProgress;
use uast_mozilla::MozillaLoader;

fn write(root: &Path, relative: &str, contents: &str) {
    let path = root.join(relative);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, contents).unwrap();
}

/// A checkout with an exported build: `mozinfo.json`, a `backend.mk`, the
/// global configured flags in `config/autoconf.mk`, and a `dist_include`
/// manifest naming the headers the build exports.
fn exported_checkout() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "moz.configure", "");
    write(root, "xpcom/base/Foo.cpp", "int foo() { return 1; }\n");
    write(root, "xpcom/base/Foo.h", "int foo();\n");
    write(
        root,
        "out/obj/mozinfo.json",
        r#"{"os": "linux", "processor": "x86_64", "debug": true}"#,
    );
    write(
        root,
        "out/obj/config/autoconf.mk",
        "CXX = clang++\n\
         DEFINES += -DGLOBAL_FLAG=1 -DMOZ_BUILD\n\
         OS_CPPFLAGS += -include mozilla-config.h\n\
         COMPUTED_CXXFLAGS += -fno-rtti\n",
    );
    write(
        root,
        "out/obj/xpcom/base/backend.mk",
        "CPPSRCS += Foo.cpp\n\
         LOCAL_INCLUDES += -I$(DEPTH)/dist/include\n\
         LIBRARY_NAME = xpcombase\n",
    );
    write(
        root,
        "out/obj/dist/include/_build_manifests/install/dist_include",
        "xpcom/base/Foo.h -> mozilla/Foo.h\n",
    );
    dir
}

#[test]
fn an_export_loads_with_global_flags_forced_includes_and_dist_include() {
    let dir = exported_checkout();
    let root = dir.path();
    let graph = MozillaLoader
        .load(root, &BuildSelection::default(), &NullProgress)
        .unwrap();
    assert_eq!(graph.system, BuildSystem::Mozilla);
    assert_eq!(graph.build_dir, "out/obj");
    assert_eq!(graph.configured.as_ref().unwrap().os, "linux");
    assert_eq!(graph.configured.as_ref().unwrap().cpu, "x86_64");
    let target = &graph.targets["//xpcom/base:base"];
    // The source and the header the install manifest resolved.
    assert!(target.sources.iter().any(|s| s == "xpcom/base/Foo.cpp"));
    assert!(target.sources.iter().any(|s| s == "xpcom/base/Foo.h"));
    // The global configured definitions and flags.
    assert!(target.defines.iter().any(|s| s == "-DGLOBAL_FLAG=1"));
    assert!(target.defines.iter().any(|s| s == "-DMOZ_BUILD"));
    assert!(target.cflags_cc.iter().any(|s| s == "-fno-rtti"));
    // The forced `-include` from config/autoconf.mk.
    let include_at = target
        .cflags_cc
        .windows(2)
        .position(|pair| pair == ["-include", "mozilla-config.h"])
        .expect("forced include in computed C++ flags");
    assert_eq!(include_at, 0);
    // The compiler named by config/autoconf.mk is the toolchain.
    assert!(graph.toolchains.contains_key("clang"));
    let toolchain = &graph.toolchains["clang"];
    assert_eq!(toolchain.cxx.as_deref(), Some("clang++"));
    assert_eq!(toolchain.c.as_deref(), Some("clang"));
}

#[test]
fn a_checkout_with_no_export_is_refused_with_what_to_run() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "moz.configure", "");
    let error = MozillaLoader
        .load(root, &BuildSelection::default(), &NullProgress)
        .expect_err("refused");
    let message = error.to_string();
    assert!(message.contains("mozinfo.json"), "{message}");
    assert!(message.contains("mach build-backend"), "{message}");
}

#[test]
fn unified_translation_units_are_refused_by_name() {
    let dir = exported_checkout();
    let root = dir.path();
    write(
        root,
        "out/obj/xpcom/base/backend.mk",
        "UNIFIED_CPPSRCS := Unified_cpp_xpcom_base0.cpp\n\
         CPPSRCS += $(UNIFIED_CPPSRCS)\n",
    );
    let error = MozillaLoader
        .load(root, &BuildSelection::default(), &NullProgress)
        .expect_err("refused");
    let message = error.to_string();
    assert!(message.contains("UNIFIED_CPPSRCS"), "{message}");
}

#[test]
fn a_named_target_selects_its_directory() {
    let dir = exported_checkout();
    let root = dir.path();
    let selection = BuildSelection {
        targets: vec!["//xpcom/base:libs".into()],
        ..BuildSelection::default()
    };
    let graph = MozillaLoader.load(root, &selection, &NullProgress).unwrap();
    assert_eq!(graph.default_targets, ["//xpcom/base:base"]);
}

#[test]
fn a_selected_non_unified_target_loads_beside_an_unselected_unified_directory() {
    let dir = exported_checkout();
    let root = dir.path();
    write(root, "dom/base/Bar.cpp", "int bar() { return 2; }\n");
    write(
        root,
        "out/obj/dom/base/backend.mk",
        "UNIFIED_CPPSRCS := Unified_cpp_dom_base0.cpp\n\
         CPPSRCS += $(UNIFIED_CPPSRCS)\n",
    );
    let selection = BuildSelection {
        targets: vec!["//xpcom/base:base".into()],
        ..BuildSelection::default()
    };
    let graph = MozillaLoader
        .load(root, &selection, &NullProgress)
        .expect("the selected non-unified target loads");
    assert!(graph.targets.contains_key("//xpcom/base:base"));
    assert!(!graph.targets.contains_key("//dom/base:base"));

    let unified = BuildSelection {
        targets: vec!["//dom/base:base".into()],
        ..BuildSelection::default()
    };
    let error = MozillaLoader
        .load(root, &unified, &NullProgress)
        .expect_err("selecting the unified directory is refused");
    assert!(error.to_string().contains("UNIFIED_CPPSRCS"), "{error}");
}
