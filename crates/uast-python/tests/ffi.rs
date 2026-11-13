//! ctypes ABI integration: structures, output pointers and C callbacks.
#![cfg(unix)]
use std::path::PathBuf;
use std::process::Command;
use uast_python::{ScriptEnvironment, ScriptRun};

fn run_worker(script: &std::path::Path, args: &[String], cwd: &std::path::Path) -> ScriptRun {
    std::thread::scope(|scope| {
        scope
            .spawn(move || {
                let mut environment = ScriptEnvironment::new(&cwd.to_string_lossy());
                environment.native_directory_isolation = true;
                ScriptRun::within(&script.to_string_lossy(), args, environment).unwrap()
            })
            .join()
            .unwrap()
    })
}

fn directory(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("uast-ffi-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn layouts_values_pointers_and_callbacks() {
    let dir = directory("abi");
    std::fs::write(
        dir.join("fixture.c"),
        r#"
        #include <stddef.h>
        #include <stdlib.h>
        #include <stdio.h>
        #include <string.h>
        #include <unistd.h>
        typedef struct { unsigned tag; void *data[3]; } Cursor;
        typedef struct { unsigned tag; double value; } Pair;
        Pair transform(Pair p) { p.tag += 2; p.value *= 3; return p; }
        static int live_count;
        static int release_count;
        typedef struct { void *p; } Owned;
        Owned make_owned(void) { Owned o = {malloc(1)}; ++live_count; return o; }
        void destroy_owned(Owned o) { free(o.p); --live_count; ++release_count; }
        void *make_pointer(void) { ++live_count; return malloc(1); }
        int releases(void) { return release_count; }
        int live(void) { return live_count; }
        void visit_void(void (*callback)(unsigned), unsigned n) { callback(n); }
        void *echo_pointer(void *p) { return p; }
        int directory_is(const char *expected) {
            char buffer[4096];
            for (int i = 0; i < 10; ++i) {
                if (!getcwd(buffer, sizeof(buffer)) || strcmp(expected, buffer)) return 0;
                usleep(1000);
            }
            return 1;
        }
        size_t cursor_size(void) { return sizeof(Cursor); }
        void output(unsigned *p) { *p = 123; }
        const char *message(void) { return "native Clang bridge"; }
        int visit(int (*callback)(Cursor, Cursor, void *), void *data) {
            Cursor a = {7, {0, 0, 0}}, b = {9, {0, 0, 0}};
            return callback(a, b, data);
        }
    "#,
    )
    .unwrap();
    let library = dir.join(if cfg!(target_os = "macos") {
        "fixture.dylib"
    } else {
        "fixture.so"
    });
    let built = Command::new("cc")
        .args(["-shared", "-fPIC"])
        .arg(dir.join("fixture.c"))
        .arg("-o")
        .arg(&library)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let script = dir.join("main.py");
    std::fs::write(
        &script,
        r#"
from ctypes import *
import sys
lib = CDLL(sys.argv[1])
class Cursor(Structure):
    _fields_ = [('tag', c_uint), ('data', c_void_p * 3)]
class Pair(Structure):
    _fields_ = [('tag', c_uint), ('value', c_double)]
lib.cursor_size.argtypes = []
lib.cursor_size.restype = c_size_t
print(sizeof(Cursor) == lib.cursor_size(), Cursor.data.offset == alignment(c_void_p))
lib.transform.argtypes = [Pair]
lib.transform.restype = Pair
p = lib.transform(Pair(4, 2.5))
print(p.tag, p.value)
lib.output.argtypes = [POINTER(c_uint)]
lib.output.restype = None
n = c_uint(0)
lib.output(byref(n))
print(n.value, pointer(n).contents.value)
lib.message.argtypes = []
lib.message.restype = c_char_p
print(lib.message().decode())
VISIT = CFUNCTYPE(c_int, Cursor, Cursor, py_object)
seen = []
def visit(a, b, data):
    data.append((a.tag, b.tag))
    return a.tag + b.tag
callback = VISIT(visit)
lib.visit.argtypes = [VISIT, py_object]
lib.visit.restype = c_int
print(lib.visit(callback, seen), seen)
VOID = CFUNCTYPE(None, c_uint)
lib.visit_void.argtypes = [VOID, c_uint]
lib.visit_void.restype = None
lib.visit_void(VOID(lambda n: seen.append(n)), 42)
print(seen[-1])
lib.echo_pointer.argtypes = [POINTER(c_void_p)]
lib.echo_pointer.restype = c_void_p
p = cast(c_void_p(123), POINTER(c_void_p))
print(lib.echo_pointer(p))
class Owned(Structure):
    _fields_ = [('p', c_void_p)]
    def __del__(self): lib.destroy_owned(self)
lib.make_owned.argtypes = []
lib.make_owned.restype = Owned
lib.destroy_owned.argtypes = [Owned]
lib.destroy_owned.restype = None
lib.live.argtypes = []
lib.live.restype = c_int
owned = lib.make_owned()
print(lib.live())
del owned
print(lib.live())
"#,
    )
    .unwrap();
    let args = vec![library.to_string_lossy().into_owned()];
    // Verified against python3 with the same C fixture.
    let expected = "True True\n6 7.5\n123 123\nnative Clang bridge\n16 [(7, 9)]\n42\n123\n1\n0\n";
    if std::env::var_os("UAST_VERIFY_CPYTHON").is_some() {
        let output = Command::new("python3")
            .arg(&script)
            .args(&args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(String::from_utf8(output.stdout).unwrap(), expected);
    }
    let cwd = if cfg!(target_os = "linux") {
        dir.clone()
    } else {
        std::env::current_dir().unwrap()
    };
    let run = run_worker(&script, &args, &cwd);
    assert_eq!(run.status, 0, "{}\n{}", run.stdout, run.stderr);
    assert_eq!(run.stdout, expected);
    // CPython runs __del__ on borrowed structure views too. Its ownership
    // attributes let the wrapper release only the actual owning handle.
    let ownership = dir.join("ownership.py");
    std::fs::write(
        &ownership,
        r#"
from ctypes import *
import sys
lib = CDLL(sys.argv[1])
calls = []
class Owned(Structure):
    _fields_ = [('p', c_void_p)]
    def __del__(self):
        owning = self._b_base_ is None and self._b_needsfree_ == 1
        calls.append(owning)
        if owning:
            lib.destroy_owned(self)
class Holder(Structure):
    _fields_ = [('item', Owned)]
lib.make_owned.argtypes = []
lib.make_owned.restype = Owned
lib.destroy_owned.argtypes = [Owned]
lib.destroy_owned.restype = None
lib.make_pointer.argtypes = []
lib.make_pointer.restype = c_void_p
lib.live.argtypes = []
lib.live.restype = c_int
lib.releases.argtypes = []
lib.releases.restype = c_int
before = lib.releases()
owned = lib.make_owned()
view = pointer(owned)[0]
assert view._b_base_ is not None and view._b_needsfree_ == 0
assert view.p == owned.p
del view
print(lib.live())
holder = Holder(owned)
view = holder.item
assert view._b_base_ is holder and view._b_needsfree_ == 0
del view
print(lib.live())
view = pointer(owned).contents
assert view._b_base_ is not None and view._b_needsfree_ == 0
del view
print(lib.live())
view = Owned.from_address(addressof(owned))
assert view._b_base_ is None and view._b_needsfree_ == 0
del view
print(lib.live())
del holder, owned
print(lib.live(), lib.releases() - before)
constructed = Owned(lib.make_pointer())
assert constructed._b_base_ is None and constructed._b_needsfree_ == 1
del constructed
print(lib.live(), lib.releases() - before)
print(calls.count(False), calls.count(True))
"#,
    )
    .unwrap();
    let expected = "1\n1\n1\n1\n0 1\n0 2\n4 2\n";
    if std::env::var_os("UAST_VERIFY_CPYTHON").is_some() {
        let reference = Command::new("python3")
            .arg(&ownership)
            .args(&args)
            .output()
            .unwrap();
        assert!(
            reference.status.success(),
            "{}",
            String::from_utf8_lossy(&reference.stderr)
        );
        assert_eq!(String::from_utf8(reference.stdout).unwrap(), expected);
    }
    let run = run_worker(&ownership, &args, &cwd);
    assert_eq!(run.status, 0, "{}\n{}", run.stdout, run.stderr);
    assert_eq!(run.stdout, expected);
    #[cfg(target_os = "linux")]
    {
        let before = std::env::current_dir().unwrap();
        let parallel = dir.join("parallel.py");
        std::fs::write(&parallel, "from ctypes import *\nimport sys\nlib = CDLL(sys.argv[1])\nlib.directory_is.argtypes = [c_char_p]\nlib.directory_is.restype = c_int\nassert lib.directory_is(sys.argv[2].encode()) == 1\n").unwrap();
        std::thread::scope(|scope| {
            let mut runs = vec![];
            for n in 0..6 {
                let cwd = dir.join(format!("cwd{n}"));
                std::fs::create_dir_all(&cwd).unwrap();
                let script = parallel.clone();
                let library = library.clone();
                runs.push(scope.spawn(move || {
                    let args = vec![
                        library.to_string_lossy().into_owned(),
                        cwd.to_string_lossy().into_owned(),
                    ];
                    let run = run_worker(&script, &args, &cwd);
                    assert_eq!(run.status, 0, "{}", run.stderr);
                }));
            }
            for run in runs {
                run.join().unwrap();
            }
        });
        assert_eq!(std::env::current_dir().unwrap(), before);
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
#[ignore = "requires UAST_TEST_CLANG_BINDINGS and UAST_TEST_LIBCLANG"]
fn clang_bindings_smoke() {
    let bindings = std::env::var_os("UAST_TEST_CLANG_BINDINGS").unwrap();
    let library = std::env::var("UAST_TEST_LIBCLANG").unwrap();
    let dir = directory("clang");
    let script = dir.join("main.py");
    std::fs::write(&script, r#"
import sys
sys.path.insert(0, sys.argv[1])
from clang import cindex
cindex.Config.set_library_file(sys.argv[2])
index = cindex.Index.create()
tu = index.parse('fixture.cc', args=['-std=c++20'], unsaved_files=[('fixture.cc', 'struct A { int value; };')])
nodes = [c for c in tu.cursor.get_children() if c.spelling == 'A']
print(nodes[0].spelling, nodes[0].type.get_size())
print([c.spelling for c in nodes[0].get_children()])
"#).unwrap();
    let args = vec![bindings.to_string_lossy().into_owned(), library];
    let cwd = if cfg!(target_os = "linux") {
        dir.clone()
    } else {
        std::env::current_dir().unwrap()
    };
    let run = run_worker(&script, &args, &cwd);
    assert_eq!(run.status, 0, "{}\n{}", run.stdout, run.stderr);
    assert_eq!(run.stdout, "A 4\n['value']\n");
    std::fs::remove_dir_all(dir).unwrap();
}

#[cfg(target_os = "linux")]
#[test]
fn native_directory_isolation_requires_explicit_worker_opt_in() {
    // Directory sharing must be tested in its own process so the probe's
    // intentional shared chdir cannot affect another test.
    if std::env::var_os("UAST_NATIVE_CWD_PROBE").is_none() {
        let output = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "native_directory_isolation_requires_explicit_worker_opt_in",
                "--nocapture",
            ])
            .env("UAST_NATIVE_CWD_PROBE", "1")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }
    let before = std::env::current_dir().unwrap();
    let dir = directory("no-implicit-isolation");
    let script = dir.join("main.py");
    std::fs::write(&script, "from ctypes import CDLL\nCDLL('/not-a-library')\n").unwrap();
    let run = ScriptRun::of(&script.to_string_lossy(), &[], &dir.to_string_lossy()).unwrap();
    assert_eq!(run.status, 1);
    assert!(
        run.stderr
            .contains("explicit opt-in on a dedicated worker thread"),
        "{}",
        run.stderr
    );
    let changed = std::sync::Barrier::new(2);
    let restore = std::sync::Barrier::new(2);
    let shares_directory = std::thread::scope(|scope| {
        let worker = scope.spawn(|| {
            std::env::set_current_dir(&dir).unwrap();
            changed.wait();
            restore.wait();
            std::env::set_current_dir(&before).unwrap();
        });
        changed.wait();
        let shared = std::env::current_dir().unwrap() == dir;
        restore.wait();
        worker.join().unwrap();
        shared
    });
    assert!(
        shares_directory,
        "the caller was silently detached from the shared filesystem context"
    );
    std::fs::remove_dir_all(dir).unwrap();
}
