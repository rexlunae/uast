//! Scripts run in-process on the real machine, in a directory of their own.
#![cfg(unix)]

use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::PathBuf;
use uast_python::ScriptRun;

fn directory(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("uast-python-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    root
}

#[test]
fn shutil_keeps_links_and_metadata() {
    let root = directory("shutil");
    std::fs::create_dir_all(root.join("projects")).unwrap();
    std::fs::write(root.join("projects/project.py"), "keep").unwrap();
    std::fs::create_dir_all(root.join("cache")).unwrap();
    symlink(root.join("projects"), root.join("cache/link")).unwrap();
    std::fs::write(root.join("tool"), "#!/bin/sh\n").unwrap();
    std::fs::set_permissions(root.join("tool"), std::fs::Permissions::from_mode(0o751)).unwrap();
    std::fs::write(
        root.join("main.py"),
        r#"
import os, shutil, stat
shutil.rmtree("cache")
print(os.path.exists("cache"), os.path.exists("projects/project.py"))
shutil.copy2("tool", "tool2")
print(oct(os.stat("tool2").st_mode & 0o777))
os.mkdir("tree")
copied = []
shutil.copytree("projects", "projects2", copy_function=lambda s, d: copied.append(os.path.basename(s)) or shutil.copy2(s, d))
print(copied, open("projects2/project.py").read())
"#,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let mode = std::fs::metadata(root.join("tool2")).map(|m| m.permissions().mode() & 0o777);
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(run.stdout, "False True\n0o751\n['project.py'] keep\n");
    assert_eq!(mode.unwrap(), 0o751);
}
