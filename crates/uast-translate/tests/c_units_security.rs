//! Review focus #2: compiler probing refuses an in-tree compiler, including
//! one reached through a symlink, before spawning it.
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use uast_build::{
    BuildGraph, BuildLoader, BuildSelection, BuildSystem, PlatformNames, Target, TargetKind,
    Toolchain,
};
use uast_core::NullProgress;
use uast_mozilla::MozillaLoader;
use uast_translate::c_units::Units;

fn write(root: &Path, relative: &str, contents: &str) {
    let path = root.join(relative);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, contents).unwrap();
}

#[cfg(unix)]
fn script(root: &Path, relative: &str, marker: &str) {
    use std::os::unix::fs::PermissionsExt;
    let path = root.join(relative);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        format!(
            "#!/bin/sh\ntouch '{}'\nexit 0\n",
            root.join(marker).display()
        ),
    )
    .unwrap();
    let mut permissions = std::fs::metadata(&path).unwrap().permissions();
    permissions.set_mode(0o755);
    std::fs::set_permissions(&path, permissions).unwrap();
}

fn graph_with_compiler(compiler: &str, build_dir: &str) -> Arc<BuildGraph> {
    let mut target = Target::new(TargetKind::SourceSet, "//tc:host");
    target.sources = vec!["a.cpp".into()];
    let mut targets = BTreeMap::new();
    targets.insert("//:app".to_string(), target);
    let mut toolchains = BTreeMap::new();
    toolchains.insert(
        "//tc:host".to_string(),
        Toolchain {
            c: Some(compiler.into()),
            cxx: Some(compiler.into()),
            asm: None,
        },
    );
    Arc::new(BuildGraph {
        system: BuildSystem::Gn,
        build_dir: build_dir.into(),
        targets,
        default_targets: vec!["//:app".into()],
        toolchains,
        platforms: PlatformNames::default(),
        configured: None,
        unknown: vec![],
    })
}

#[cfg(unix)]
#[test]
fn an_in_tree_compiler_is_refused_before_spawning() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "a.cpp", "int main() { return 0; }\n");
    script(root, "clang++", "ran");
    let graph = graph_with_compiler("./clang++", "");
    let mut units = Units::new(root, graph);
    let error = units.preprocess("a.cpp").expect_err("refused");
    let message = format!("{error:#}");
    assert!(message.contains("inside the tree"), "{message}");
    assert!(
        !root.join("ran").exists(),
        "the in-tree compiler was executed"
    );
}

#[cfg(unix)]
#[test]
fn a_symlink_inside_the_tree_to_an_in_tree_compiler_is_refused_before_spawning() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "a.cpp", "int main() { return 0; }\n");
    script(root, "clang++", "ran");
    std::fs::create_dir_all(root.join("tools")).unwrap();
    std::os::unix::fs::symlink(root.join("clang++"), root.join("tools/cc")).unwrap();
    let graph = graph_with_compiler("tools/cc", "");
    let mut units = Units::new(root, graph);
    let error = units.preprocess("a.cpp").expect_err("refused");
    assert!(
        format!("{error:#}").contains("inside the tree"),
        "{error:#}"
    );
    assert!(
        !root.join("ran").exists(),
        "the symlinked compiler was executed"
    );
}

#[cfg(unix)]
#[test]
fn a_symlinked_checkout_cannot_hide_an_in_tree_compiler() {
    let dir = tempfile::tempdir().unwrap();
    let real_parent = dir.path().join("private");
    let root = real_parent.join("project");
    std::fs::create_dir_all(&root).unwrap();
    write(&root, "a.cpp", "int main() { return 0; }\n");
    script(&root, "clang++", "ran");
    let link_parent = dir.path().join("var");
    std::os::unix::fs::symlink(&real_parent, &link_parent).unwrap();
    let compiler = link_parent.join("project/clang++");
    let graph = graph_with_compiler(&compiler.to_string_lossy(), "");
    let mut units = Units::new(&root, graph);
    let error = units.preprocess("a.cpp").expect_err("refused");
    assert!(
        format!("{error:#}").contains("inside the tree"),
        "{error:#}"
    );
    assert!(
        !root.join("ran").exists(),
        "the symlinked compiler was executed"
    );
}

#[cfg(unix)]
#[test]
fn a_backend_mk_compiler_inside_the_tree_is_refused_before_spawning() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "moz.configure", "");
    write(root, "xpcom/base/a.cpp", "int foo() { return 1; }\n");
    script(root, "clang++", "ran");
    write(
        root,
        "out/obj/mozinfo.json",
        r#"{"os": "linux", "processor": "x86_64"}"#,
    );
    let compiler = root.join("clang++");
    write(
        root,
        "out/obj/xpcom/base/backend.mk",
        &format!("CXX = {}\nCPPSRCS += a.cpp\n", compiler.display()),
    );
    let graph = MozillaLoader
        .load(root, &BuildSelection::default(), &NullProgress)
        .unwrap();
    let mut units = Units::new(root, Arc::new(graph));
    let error = units.preprocess("xpcom/base/a.cpp").expect_err("refused");
    assert!(
        format!("{error:#}").contains("inside the tree"),
        "{error:#}"
    );
    assert!(
        !root.join("ran").exists(),
        "the backend.mk compiler was executed"
    );
}

#[cfg(unix)]
#[test]
fn a_backend_mk_response_file_flag_is_refused_before_spawning() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("root");
    let tools = dir.path().join("tools");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&tools).unwrap();
    write(&root, "moz.configure", "");
    write(&root, "xpcom/base/a.cpp", "int foo() { return 1; }\n");
    write(
        &root,
        "out/obj/mozinfo.json",
        r#"{"os": "linux", "processor": "x86_64"}"#,
    );
    let compiler = tools.join("fake-clang++");
    let marker = dir.path().join("ran");
    std::fs::write(
        &compiler,
        format!("#!/bin/sh\ntouch '{}'\nexit 0\n", marker.display()),
    )
    .unwrap();
    let mut permissions = std::fs::metadata(&compiler).unwrap().permissions();
    permissions.set_mode(0o755);
    std::fs::set_permissions(&compiler, permissions).unwrap();
    write(
        &root,
        "out/obj/xpcom/base/backend.mk",
        &format!(
            "CXX = {}\nCXXFLAGS += @/tmp/review_exec.rsp\nCPPSRCS += a.cpp\n",
            compiler.display()
        ),
    );
    let graph = MozillaLoader
        .load(&root, &BuildSelection::default(), &NullProgress)
        .unwrap();
    let mut units = Units::new(&root, Arc::new(graph));
    let error = units.preprocess("xpcom/base/a.cpp").expect_err("refused");
    let message = format!("{error:#}");
    assert!(message.contains("response file"), "{message}");
    assert!(
        !marker.exists(),
        "the compiler was spawned with the response-file flag"
    );
}
