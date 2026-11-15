//! Scripts run with their file accesses recorded, and in a virtual tree
//! whose directories are elsewhere on the machine.
#![cfg(unix)]

use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use uast_python::{
    CompiledModules, EvaluatedModule, MappedEnvironment, PathMap, ScriptEnvironment, ScriptRun,
    TracedEnvironment,
};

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
fn traced_and_mapped_scripts_cannot_access_native_libraries_or_raw_memory() {
    let root = directory("confined-ffi");
    std::fs::write(
        root.join("main.py"),
        r#"
import _native_ffi as ffi
from ctypes import CDLL
for action in [lambda: CDLL('/not-a-library'), lambda: ffi.view(1, 8, None),
               lambda: ffi.string(1), lambda: ffi.object(1),
               lambda: ffi.call(1, 'void', [], [])]:
    try:
        action()
    except OSError:
        print('blocked')
"#,
    )
    .unwrap();
    let traced = TracedEnvironment::new(ScriptEnvironment::new(&text(&root)));
    let run = ScriptRun::with(traced, "main.py", &[]).unwrap();
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(run.stdout, "blocked\nblocked\nblocked\nblocked\nblocked\n");
    let map = PathMap::new().with("/src", &text(&root)).confined();
    let mapped = MappedEnvironment::new(ScriptEnvironment::new(&text(&root)), map, "/src");
    let run = ScriptRun::with(mapped, "main.py", &[]).unwrap();
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(run.stdout, "blocked\nblocked\nblocked\nblocked\nblocked\n");
    std::fs::remove_dir_all(root).unwrap();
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
        // A virtual name for the temporary directory that cannot hold the
        // test's own directory, which is under the system's (`/tmp` on
        // Linux).
        .with("/scratch", &text(&out.join("tmp")))
        .confined();
    let environment = MappedEnvironment::new(ScriptEnvironment::new(&text(&out)), map, "/src")
        .with_variable("TMPDIR", "/scratch");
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
        Some("/scratch True"),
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

#[test]
fn whether_a_path_is_an_input_is_decided_when_it_is_touched() {
    let root = directory("decided");
    std::fs::write(root.join("data.txt"), "old").unwrap();
    std::fs::write(
        root.join("main.py"),
        r#"
import os
data = open("data.txt").read()
open("data.txt", "w").write(data + " and new")
open("data.txt").read()
os.mkdir("made")
open("made/one", "w").write("1")
print(os.listdir("made"))
try:
    open("missing.txt").read()
except FileNotFoundError:
    print("fell back")
try:
    os.listdir("no-such-dir")
except FileNotFoundError:
    print("fell back again")
"#,
    )
    .unwrap();
    let environment = TracedEnvironment::new(ScriptEnvironment::new(&text(&root)));
    let accesses = environment.accesses();
    let run = ScriptRun::with(environment, "main.py", &[]).unwrap();
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(run.stderr, "");
    assert_eq!(run.stdout, "['one']\nfell back\nfell back again\n");
    let accesses = accesses.borrow();
    let at = |name: &str| text(&root.join(name));
    // Read before it was overwritten: an input, though the run wrote it.
    assert!(accesses.inputs().contains(&at("data.txt")), "{accesses:?}");
    assert!(accesses.written.contains(&at("data.txt")), "{accesses:?}");
    // A directory the run made and then listed is its own.
    assert!(accesses.written.contains(&at("made")), "{accesses:?}");
    assert!(!accesses.listed.contains(&at("made")), "{accesses:?}");
    // What it failed to read or list, it depends on not being there.
    assert!(accesses.probed.contains(&at("missing.txt")), "{accesses:?}");
    assert!(accesses.probed.contains(&at("no-such-dir")), "{accesses:?}");
    assert!(!accesses.inputs().contains(&at("missing.txt")));
}

#[test]
fn the_directories_above_a_virtual_one_lead_to_it() {
    let root = directory("above");
    let source = root.join("checkout");
    let out = root.join("cargo-out");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(source.join("a.txt"), "a").unwrap();
    std::fs::write(out.join("made.txt"), "m").unwrap();
    std::fs::write(
        source.join("step.py"),
        r#"
import os
print(sorted(os.listdir("/src")))
print(os.path.isdir("/src/out"), os.path.exists("/src/out"), os.listdir("/src/out"))
print(os.stat("/src/out").st_size, sorted(os.listdir("/")))
print([p for p, d, f in os.walk("/src/out")])
"#,
    )
    .unwrap();
    let map = PathMap::new()
        .with("/src", &text(&source))
        .with("/src/out/Release", &text(&out))
        .confined();
    let environment = MappedEnvironment::new(ScriptEnvironment::new(&text(&out)), map, "/src");
    let escaped = environment.escaped();
    let run = ScriptRun::with(environment, "step.py", &[]).unwrap();
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "['a.txt', 'out', 'step.py']\nTrue True ['Release']\n0 ['src']\n['/src/out', '/src/out/Release']\n"
    );
    assert!(escaped.borrow().is_empty(), "{:?}", escaped.borrow());
}

#[test]
fn a_confined_run_neither_follows_links_out_nor_runs_programs() {
    let root = directory("links");
    let source = root.join("checkout");
    let out = root.join("cargo-out");
    std::fs::create_dir_all(source.join("sub")).unwrap();
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(root.join("secret.txt"), "outside").unwrap();
    std::fs::write(source.join("sub/inside.txt"), "inside").unwrap();
    symlink(&root, source.join("out-link")).unwrap();
    symlink(source.join("sub"), source.join("in-link")).unwrap();
    std::fs::write(
        source.join("step.py"),
        r#"
import os, subprocess
print(open("in-link/inside.txt").read())
for attempt in (lambda: open("out-link/secret.txt").read(),
                lambda: open("out-link/new.txt", "w").write("x"),
                lambda: subprocess.run(["/bin/echo", "hello"])):
    try:
        attempt()
        print("allowed")
    except PermissionError:
        print("refused")
print(os.path.exists("out-link/secret.txt"))
"#,
    )
    .unwrap();
    let map = PathMap::new()
        .with("/src", &text(&source))
        .with("/out", &text(&out))
        .confined();
    let environment = MappedEnvironment::new(ScriptEnvironment::new(&text(&out)), map, "/src");
    let escaped = environment.escaped();
    let run = ScriptRun::with(environment, "step.py", &[]).unwrap();
    let wrote_outside = root.join("new.txt").exists();
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(run.stderr, "");
    assert_eq!(run.stdout, "inside\nrefused\nrefused\nrefused\nFalse\n");
    assert!(!wrote_outside);
    let escaped = escaped.borrow();
    assert!(escaped.contains("/src/out-link/secret.txt"), "{escaped:?}");
    assert!(escaped.contains("/src/out-link/new.txt"), "{escaped:?}");
    assert!(escaped.contains("/bin/echo"), "{escaped:?}");
}

#[test]
fn a_file_above_a_virtual_directory_is_a_directory_and_nothing_else() {
    let root = directory("file-above");
    let source = root.join("checkout");
    let out = root.join("cargo-out");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&out).unwrap();
    // The checkout has a file where the virtual tree has a directory.
    std::fs::write(source.join("out"), "the checkout's own").unwrap();
    std::fs::write(
        source.join("step.py"),
        r#"
import os
print(os.path.isdir("/src/out"), os.path.isfile("/src/out"))
for name, attempt in (
    ("read", lambda: open("/src/out").read()),
    ("write", lambda: open("/src/out", "w").write("x")),
    ("append", lambda: open("/src/out", "a").write("x")),
    ("remove", lambda: os.remove("/src/out")),
    ("rename from", lambda: os.rename("/src/out", "/src/moved")),
    ("rename to", lambda: os.rename("/src/step.py", "/src/out")),
    ("mkdir", lambda: os.mkdir("/src/out")),
    ("chmod", lambda: os.chmod("/src/out", 0o600)),
    ("utime", lambda: os.utime("/src/out", (1, 1))),
    ("symlink", lambda: os.symlink("/src/step.py", "/src/out")),
    ("readlink", lambda: os.readlink("/src/out")),
):
    try:
        attempt()
        print(name, "allowed")
    except OSError as e:
        print(name, type(e).__name__, e.errno)
"#,
    )
    .unwrap();
    let map = PathMap::new()
        .with("/src", &text(&source))
        .with("/src/out/Release", &text(&out));
    let environment = MappedEnvironment::new(ScriptEnvironment::new(&text(&out)), map, "/src");
    let run = ScriptRun::with(environment, "step.py", &[]).unwrap();
    let file = std::fs::read_to_string(source.join("out"));
    let moved = source.join("moved").exists();
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "True False\n\
         read IsADirectoryError 21\n\
         write IsADirectoryError 21\n\
         append IsADirectoryError 21\n\
         remove IsADirectoryError 21\n\
         rename from PermissionError 13\n\
         rename to IsADirectoryError 21\n\
         mkdir FileExistsError 17\n\
         chmod PermissionError 13\n\
         utime PermissionError 13\n\
         symlink FileExistsError 17\n\
         readlink OSError 22\n"
    );
    // Nothing reached the checkout's file.
    assert_eq!(file.unwrap(), "the checkout's own");
    assert!(!moved);
}

#[test]
fn a_link_is_looked_at_where_it_is_and_followed_where_it_leads() {
    let root = directory("broken-links");
    let source = root.join("checkout");
    std::fs::create_dir_all(&source).unwrap();
    symlink("/nowhere-outside/secret", source.join("broken")).unwrap();
    symlink(source.join("missing.txt"), source.join("dangling")).unwrap();
    std::fs::write(
        source.join("step.py"),
        r#"
import os
print(os.path.islink("/src/broken"), os.readlink("/src/broken"))
print(os.path.islink("/src/dangling"), os.path.exists("/src/dangling"))
for path in ("/src/broken", "/src/dangling"):
    try:
        open(path).read()
    except OSError as e:
        print(type(e).__name__)
os.remove("/src/dangling")
print(os.path.islink("/src/dangling"))
"#,
    )
    .unwrap();
    let map = PathMap::new().with("/src", &text(&source)).confined();
    let environment = MappedEnvironment::new(ScriptEnvironment::new(&text(&source)), map, "/src");
    let escaped = environment.escaped();
    let run = ScriptRun::with(environment, "step.py", &[]).unwrap();
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "True /nowhere-outside/secret\nTrue False\nPermissionError\nFileNotFoundError\nFalse\n"
    );
    // Looking at the link is no escape; reading through it is.
    let escaped: Vec<String> = escaped.borrow().iter().cloned().collect();
    assert_eq!(escaped, ["/src/broken"]);
}

#[test]
fn nothing_beneath_a_read_only_directory_is_changed() {
    let root = directory("read-only");
    let source = root.join("checkout");
    let out = root.join("cargo-out");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(source.join("a.txt"), "a").unwrap();
    // A link in the writable directory that leads into the read-only one.
    symlink(source.join("a.txt"), out.join("into-source")).unwrap();
    std::fs::write(
        source.join("step.py"),
        r#"
import os
open("/src/out/Release/ok.txt", "w").write("written")
for name, attempt in (
    ("new file", lambda: open("/src/new.txt", "w").write("x")),
    ("append", lambda: open("/src/a.txt", "a").write("x")),
    ("update", lambda: open("/src/a.txt", "r+").write("x")),
    ("mkdir", lambda: os.mkdir("/src/d")),
    ("remove", lambda: os.remove("/src/a.txt")),
    ("rename from", lambda: os.rename("/src/a.txt", "/src/out/Release/a.txt")),
    ("rename to", lambda: os.rename("/src/out/Release/ok.txt", "/src/ok.txt")),
    ("symlink", lambda: os.symlink("a.txt", "/src/l")),
    ("chmod", lambda: os.chmod("/src/a.txt", 0o600)),
    ("utime", lambda: os.utime("/src/a.txt", (1, 1))),
    ("through a link", lambda: open("/src/out/Release/into-source", "w").write("x")),
):
    try:
        attempt()
        print(name, "allowed")
    except OSError as e:
        print(name, e.errno)
print(open("/src/a.txt").read(), sorted(os.listdir("/src")))
"#,
    )
    .unwrap();
    let map = PathMap::new()
        .with_read_only("/src", &text(&source))
        .with("/src/out/Release", &text(&out));
    let environment = MappedEnvironment::new(ScriptEnvironment::new(&text(&out)), map, "/src");
    let escaped = environment.escaped();
    let run = ScriptRun::with(environment, "step.py", &[]).unwrap();
    let mut names: Vec<String> = std::fs::read_dir(&source)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    let a = std::fs::read_to_string(source.join("a.txt")).unwrap();
    let ok = std::fs::read_to_string(out.join("ok.txt"));
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(run.stderr, "");
    let refused: String = [
        "new file",
        "append",
        "update",
        "mkdir",
        "remove",
        "rename from",
        "rename to",
        "symlink",
        "chmod",
        "utime",
        "through a link",
    ]
    .iter()
    .map(|name| format!("{name} 30\n"))
    .collect();
    assert_eq!(
        run.stdout,
        format!("{refused}a ['a.txt', 'out', 'step.py']\n")
    );
    // The nested writable directory was written; the sources were not.
    assert_eq!(ok.unwrap(), "written");
    assert_eq!(a, "a");
    assert_eq!(names, ["a.txt", "step.py"]);
    let escaped = escaped.borrow();
    for path in [
        "/src/new.txt",
        "/src/a.txt",
        "/src/d",
        "/src/ok.txt",
        "/src/l",
        "/src/out/Release/into-source",
    ] {
        assert!(escaped.contains(path), "{path} not in {escaped:?}");
    }
}

#[test]
fn an_exclusive_creation_finds_a_link_where_it_is() {
    let root = directory("exclusive");
    let source = root.join("checkout");
    let out = root.join("cargo-out");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(source.join("a.txt"), "a").unwrap();
    // A link in the writable directory that leads into the read-only one.
    symlink(source.join("a.txt"), out.join("into-source")).unwrap();
    std::fs::write(
        source.join("step.py"),
        r#"
import pathlib
link = pathlib.Path("/src/out/Release/into-source")
for exist_ok in (False, True):
    try:
        link.touch(exist_ok=exist_ok)
        print("touched")
    except OSError as e:
        print(type(e).__name__, e.errno)
"#,
    )
    .unwrap();
    let map = PathMap::new()
        .with_read_only("/src", &text(&source))
        .with("/src/out/Release", &text(&out));
    let environment = MappedEnvironment::new(ScriptEnvironment::new(&text(&out)), map, "/src");
    let escaped = environment.escaped();
    let run = ScriptRun::with(environment, "step.py", &[]).unwrap();
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(run.stderr, "");
    // Exclusively, the link is a file that exists, and no escape; touched
    // through, it is the read-only source it leads to.
    assert_eq!(run.stdout, "FileExistsError 17\nOSError 30\n");
    let escaped: Vec<String> = escaped.borrow().iter().cloned().collect();
    assert_eq!(escaped, ["/src/out/Release/into-source"]);
}

#[test]
fn metadata_is_copied_from_a_directory_above_a_virtual_one() {
    let root = directory("copy-metadata");
    let source = root.join("checkout");
    let out = root.join("cargo-out");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(
        source.join("step.py"),
        r#"
import os, shutil, stat
target = "/src/out/Release/f.txt"
open(target, "w").write("f")
os.chmod(target, 0o600)
shutil.copymode("/src/out", target)
print(oct(stat.S_IMODE(os.stat(target).st_mode)))
os.chmod(target, 0o600)
shutil.copystat("/src/out", target)
print(oct(stat.S_IMODE(os.stat(target).st_mode)))
"#,
    )
    .unwrap();
    let map = PathMap::new()
        .with("/src", &text(&source))
        .with("/src/out/Release", &text(&out));
    let environment = MappedEnvironment::new(ScriptEnvironment::new(&text(&out)), map, "/src");
    let run = ScriptRun::with(environment, "step.py", &[]).unwrap();
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(run.stderr, "");
    // The directory stands only in the virtual tree, with the mode such a
    // directory has.
    assert_eq!(run.stdout, "0o755\n0o755\n");
}

/// A hook that answers every program, counting what it was asked.
struct Answering(std::cell::RefCell<Vec<Vec<String>>>);

impl uast_python::Programs for Answering {
    fn run(
        &self,
        request: &uast_python::RunRequest,
    ) -> Option<std::io::Result<uast_python::RunResult>> {
        self.0.borrow_mut().push(request.argv.clone());
        Some(Ok(uast_python::RunResult {
            status: 0,
            stdout: b"answered\n".to_vec(),
            stderr: Vec::new(),
        }))
    }
}

#[test]
fn programs_are_asked_first_through_a_mapped_environment_unless_confined() {
    let root = directory("programs");
    let source = root.join("checkout");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::write(
        source.join("step.py"),
        r#"
import subprocess
try:
    print(subprocess.run(["/src/tool", "/src/arg"], capture_output=True, text=True).stdout, end="")
except PermissionError:
    print("refused")
"#,
    )
    .unwrap();
    for confined in [false, true] {
        let hook = std::rc::Rc::new(Answering(Default::default()));
        let mut inner = ScriptEnvironment::new(&text(&source));
        inner.programs = Some(hook.clone());
        let map = PathMap::new().with("/src", &text(&source));
        let map = if confined { map.confined() } else { map };
        let environment = MappedEnvironment::new(TracedEnvironment::new(inner), map, "/src");
        let run = ScriptRun::with(environment, "step.py", &[]).unwrap();
        assert_eq!(run.stderr, "");
        let asked = hook.0.borrow().clone();
        if confined {
            assert_eq!(run.stdout, "refused\n");
            assert!(asked.is_empty(), "{asked:?}");
        } else {
            assert_eq!(run.stdout, "answered\n");
            // The hook is asked with the program and arguments placed on
            // the machine.
            assert_eq!(
                asked,
                [vec![text(&source.join("tool")), text(&source.join("arg"))]]
            );
        }
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn access_says_no_to_writing_what_the_map_keeps_read_only() {
    let root = directory("access-read-only");
    let source = root.join("checkout");
    let out = root.join("cargo-out");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(source.join("a.txt"), "a").unwrap();
    std::fs::write(out.join("ok.txt"), "ok").unwrap();
    symlink(source.join("a.txt"), out.join("into-source")).unwrap();
    std::fs::write(
        source.join("step.py"),
        r#"
import os
for p in ("/src/a.txt", "/src/out", "/src/out/Release", "/src/out/Release/ok.txt", "/src/out/Release/into-source"):
    print(p, os.access(p, os.R_OK), os.access(p, os.W_OK), os.access(p, os.F_OK))
"#,
    )
    .unwrap();
    let map = PathMap::new()
        .with_read_only("/src", &text(&source))
        .with("/src/out/Release", &text(&out));
    let environment = MappedEnvironment::new(ScriptEnvironment::new(&text(&out)), map, "/src");
    let run = ScriptRun::with(environment, "step.py", &[]).unwrap();
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "/src/a.txt True False True\n\
         /src/out True False True\n\
         /src/out/Release True True True\n\
         /src/out/Release/ok.txt True True True\n\
         /src/out/Release/into-source True False True\n"
    );
}

#[test]
fn an_evaluated_module_is_given_with_the_file_it_was_in_when_it_was_loaded() {
    // A module reached through a relative `sys.path` entry is loaded by a
    // relative path, which says where its file is only together with the
    // directory the program was in at that moment.
    let root = directory("evaluated-relative");
    let source = root.join("checkout");
    std::fs::create_dir_all(source.join("lib")).unwrap();
    std::fs::create_dir_all(source.join("out/Release")).unwrap();
    std::fs::create_dir_all(source.join("tools")).unwrap();
    std::fs::write(source.join("lib/helper.py"), "NAME = 'helper'\n").unwrap();
    std::fs::create_dir_all(source.join("lib/pack")).unwrap();
    std::fs::write(source.join("lib/pack/__init__.py"), "from . import part\n").unwrap();
    std::fs::write(source.join("lib/pack/part.py"), "NAME = 'part'\n").unwrap();
    std::fs::write(source.join("tools/beside.py"), "NAME = 'beside'\n").unwrap();
    std::fs::write(
        source.join("tools/step.py"),
        r#"
import os, sys
import beside
sys.path.append(os.path.join(os.pardir, os.pardir, "lib"))
import helper
os.chdir("/src")
sys.path[-1] = "lib"
import pack
print(beside.NAME, helper.NAME, helper.__file__, pack.part.NAME)
"#,
    )
    .unwrap();
    let map = PathMap::new().with_read_only("/src", &text(&source));
    let environment = MappedEnvironment::new(
        ScriptEnvironment::new(&text(&source.join("out/Release"))),
        map,
        "/src/out/Release",
    );
    let (run, evaluated) = ScriptRun::with_compiled(
        environment,
        "../../tools/step.py",
        &[],
        CompiledModules::new(),
    )
    .unwrap();
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(run.stderr, "");
    assert_eq!(run.stdout, "beside helper ../../lib/helper.py part\n");
    let module = |path: &str, name: &str, file: &str| EvaluatedModule {
        path: path.to_string(),
        name: name.to_string(),
        package: name == "pack",
        file: file.to_string(),
    };
    assert_eq!(
        evaluated,
        [
            module("/src/tools/step.py", "__main__", "/src/tools/step.py"),
            module("/src/tools/beside.py", "beside", "/src/tools/beside.py"),
            module("../../lib/helper.py", "helper", "/src/lib/helper.py"),
            module("lib/pack/__init__.py", "pack", "/src/lib/pack/__init__.py"),
            module("lib/pack/part.py", "pack.part", "/src/lib/pack/part.py"),
        ]
    );
}

/// A script that puts another program in its place, on the machine: the
/// program is told the name it was given, not the path it was found at,
/// reads the script's input (none, for a script run as a step), and its
/// status ends the script, which runs no `finally` body or exit function
/// of its own after it.
#[cfg(unix)]
#[test]
fn exec_on_the_machine_ends_the_script_with_the_programs_status() {
    let root = directory("exec");
    std::fs::write(
        root.join("step.py"),
        r#"
import atexit, os
atexit.register(lambda: print("exit function"))
print("before")
try:
    os.execv("/bin/sh", ["another name", "-c", 'echo "$0"; cat; exit 3'])
finally:
    print("finally")
"#,
    )
    .unwrap();
    let run = ScriptRun::with(ScriptEnvironment::new(&text(&root)), "step.py", &[]).unwrap();
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(
        (run.stdout.as_str(), run.stderr.as_str(), run.status),
        ("before\nanother name\n", "", 3)
    );
}
