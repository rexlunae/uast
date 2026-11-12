//! Scripts run with their file accesses recorded, and in a virtual tree
//! whose directories are elsewhere on the machine.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use uast_python::{MappedEnvironment, PathMap, ScriptEnvironment, ScriptRun, TracedEnvironment};

fn directory(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("uast-python-env-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    // The path the system gives for it, links followed, as the recorded
    // paths are.
    std::fs::canonicalize(&root).unwrap()
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[test]
fn a_traced_run_records_what_it_read_listed_and_wrote() {
    let root = directory("traced");
    std::fs::write(root.join("helper.py"), "NAME = 'helper'\n").unwrap();
    std::fs::create_dir_all(root.join("data")).unwrap();
    std::fs::write(root.join("data/one.txt"), "1").unwrap();
    std::fs::write(
        root.join("main.py"),
        r#"
import os, helper
assert not os.path.exists("missing.cfg")
names = sorted(os.listdir("data"))
total = "".join(open(os.path.join("data", n)).read() for n in names)
with open("out.txt", "w") as f:
    f.write(helper.NAME + total)
print(open("out.txt").read())
"#,
    )
    .unwrap();
    let environment = TracedEnvironment::new(ScriptEnvironment::new(&text(&root)));
    let accesses = environment.accesses();
    let run = ScriptRun::with(environment, "main.py", &[]).unwrap();
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(run.stderr, "");
    assert_eq!(run.stdout, "helper1\n");
    let accesses = accesses.borrow();
    let at = |name: &str| text(&root.join(name));
    assert!(accesses.read.contains(&at("main.py")), "{accesses:?}");
    assert!(accesses.read.contains(&at("helper.py")), "{accesses:?}");
    assert!(accesses.read.contains(&at("data/one.txt")), "{accesses:?}");
    assert!(accesses.listed.contains(&at("data")), "{accesses:?}");
    assert!(accesses.written.contains(&at("out.txt")), "{accesses:?}");
    // Asked about, not read: a dependency of its own kind.
    assert!(accesses.probed.contains(&at("missing.cfg")), "{accesses:?}");
    assert!(!accesses.read.contains(&at("missing.cfg")), "{accesses:?}");
    let inputs = accesses.inputs();
    assert!(inputs.contains(&at("helper.py")));
    assert!(!inputs.contains(&at("out.txt")), "{inputs:?}");
}

#[test]
fn a_mapped_run_sees_the_tree_it_was_written_for() {
    let root = directory("mapped");
    let source = root.join("checkout");
    let out = root.join("cargo-out");
    let other = root.join("other-out");
    std::fs::create_dir_all(source.join("tools")).unwrap();
    std::fs::create_dir_all(out.join("gen")).unwrap();
    std::fs::create_dir_all(other.join("gen/base")).unwrap();
    std::fs::write(source.join("tools/data.txt"), "source ").unwrap();
    std::fs::write(other.join("gen/base/made.txt"), "generated").unwrap();
    std::fs::write(
        source.join("tools/step.py"),
        r#"
import os, sys
here = os.getcwd()
data = open(sys.argv[1]).read() + open("gen/base/made.txt").read()
os.makedirs("gen/step", exist_ok=True)
with open(sys.argv[2], "w") as f:
    f.write(data)
print(here, os.path.abspath(sys.argv[2]), os.path.relpath(sys.argv[1]))
print(os.path.dirname(os.path.abspath(__file__)))
"#,
    )
    .unwrap();
    let map = PathMap::new()
        .with("/src", &text(&source))
        .with("/src/out/Release", &text(&out))
        .with("/src/out/Release/gen/base", &text(&other.join("gen/base")));
    let environment = TracedEnvironment::new(ScriptEnvironment::new(&text(&out)));
    let accesses = environment.accesses();
    let environment = MappedEnvironment::new(environment, map, "/src/out/Release");
    let run = ScriptRun::with(
        environment,
        "../../tools/step.py",
        &["../../tools/data.txt".into(), "gen/step/x.txt".into()],
    )
    .unwrap();
    let written = std::fs::read_to_string(out.join("gen/step/x.txt"));
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "/src/out/Release /src/out/Release/gen/step/x.txt ../../tools/data.txt\n/src/tools\n"
    );
    assert_eq!(written.unwrap(), "source generated");
    // What was recorded is where the files are on the machine.
    let inputs = accesses.borrow().inputs();
    assert!(
        inputs.contains(&text(&source.join("tools/data.txt"))),
        "{inputs:?}"
    );
    assert!(
        inputs.contains(&text(&source.join("tools/step.py"))),
        "{inputs:?}"
    );
    assert!(
        inputs.contains(&text(&other.join("gen/base/made.txt"))),
        "{inputs:?}"
    );
}

#[test]
fn a_confined_run_reaches_only_its_tree() {
    let root = directory("confined");
    let source = root.join("checkout");
    let out = root.join("cargo-out");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(out.join("tmp")).unwrap();
    std::fs::write(root.join("secret.txt"), "outside").unwrap();
    std::fs::write(
        source.join("step.py"),
        r#"
import os, sys, tempfile
print(os.path.exists(sys.argv[1]), os.path.isdir("/nowhere"))
name = tempfile.mkdtemp(suffix=".tmp")
print(os.path.dirname(name), os.path.isdir(name))
try:
    open(sys.argv[1]).read()
except OSError as e:
    print(type(e).__name__, e.filename)
open("/src/../../escape.txt", "w")
"#,
    )
    .unwrap();
    let map = PathMap::new()
        .with("/src", &text(&source))
        .with("/src/out/Release", &text(&out))
        .with("/tmp", &text(&out.join("tmp")))
        .confined();
    let environment = MappedEnvironment::new(ScriptEnvironment::new(&text(&out)), map, "/src")
        .with_variable("TMPDIR", "/tmp");
    let escaped = environment.escaped();
    let secret = text(&root.join("secret.txt"));
    let run = ScriptRun::with(environment, "step.py", std::slice::from_ref(&secret)).unwrap();
    let temporary: Vec<_> = std::fs::read_dir(out.join("tmp"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    let _ = std::fs::remove_dir_all(&root);
    let mut lines = run.stdout.lines();
    assert_eq!(lines.next(), Some("False False"), "{}", run.stdout);
    assert_eq!(
        lines.next(),
        Some("/tmp True"),
        "{}{}",
        run.stdout,
        run.stderr
    );
    let refused = lines.next().unwrap_or_default();
    assert!(
        refused.starts_with("PermissionError") && refused.contains(&secret),
        "{}",
        run.stdout
    );
    // Writing outside is refused too, and the run fails naming the path.
    assert_eq!(run.status, 1);
    assert!(
        run.stderr
            .contains("PermissionError: [Errno 13] Permission denied: '/src/../../escape.txt'"),
        "{}",
        run.stderr
    );
    assert_eq!(temporary.len(), 1, "{temporary:?}");
    assert!(temporary[0].ends_with(".tmp"));
    let escaped = escaped.borrow();
    assert!(escaped.contains(&secret), "{escaped:?}");
    assert!(escaped.contains("/nowhere"), "{escaped:?}");
    assert!(escaped.contains("/escape.txt"), "{escaped:?}");
    assert_eq!(escaped.len(), 3, "{escaped:?}");
}
