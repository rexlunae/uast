//! Scripts run in-process on the real machine, in a directory of their own.
#![cfg(unix)]

use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::PathBuf;
use uast_python::ScriptRun;

mod programs;
use programs::{Nested, ShowMode, Tool};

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
    std::fs::write(root.join("template.txt"), "template").unwrap();
    std::fs::set_permissions(
        root.join("template.txt"),
        std::fs::Permissions::from_mode(0o444),
    )
    .unwrap();
    std::fs::write(root.join("result.txt"), "old").unwrap();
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
shutil.copy2("template.txt", "result.txt")
shutil.copystat("template.txt", "result.txt")
shutil.copystat("projects", "tree")
print(open("result.txt").read(), oct(os.stat("result.txt").st_mode & 0o777))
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
    assert_eq!(
        run.stdout,
        "False True\n0o751\n['project.py'] keep\ntemplate 0o444\n"
    );
    assert_eq!(mode.unwrap(), 0o751);
}

#[test]
fn exit_statuses_and_relative_paths_are_taken_as_the_system_would() {
    let root = directory("status");
    std::fs::create_dir_all(root.join("build")).unwrap();
    std::fs::create_dir_all(root.join("out/sub")).unwrap();
    std::fs::write(root.join("out/sub/tool"), "#!/bin/sh\necho ran\n").unwrap();
    std::fs::set_permissions(
        root.join("out/sub/tool"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    std::fs::write(
        root.join("build/main.py"),
        "import subprocess, sys\nprint(subprocess.check_output(['./tool'], cwd='sub', text=True).strip())\nsys.exit(int(sys.argv[1]))\n",
    )
    .unwrap();
    let here = std::env::current_dir().unwrap();
    let script = root.join("build/main.py");
    // The script named relative to the process's directory.
    let relative: PathBuf = std::iter::repeat_n("..", here.components().count() - 1)
        .collect::<PathBuf>()
        .join(script.strip_prefix("/").unwrap());
    let out = root.join("out");
    let run = |code: &str| {
        ScriptRun::of(
            &relative.to_string_lossy(),
            &[code.to_string()],
            &out.to_string_lossy(),
        )
        .unwrap()
    };
    let (ok, wrapped, failed) = (run("0"), run("256"), run("3"));
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(ok.stderr, "");
    assert_eq!(ok.stdout, "ran\n");
    assert_eq!((ok.status, wrapped.status, failed.status), (0, 0, 3));
}

#[test]
fn a_file_the_program_made_is_written_only_while_it_is_that_file() {
    use std::fs;
    use uast_python::{Environment, RealEnvironment};
    let root = directory("owned");
    let path = root.join("made.txt");
    let path = path.to_str().unwrap();
    let mut environment = RealEnvironment;
    let made = environment.create_new(path).unwrap();
    environment.write_own(path, b"one", true, made).unwrap();
    // Another file put in its place is not written.
    let other = root.join("other.txt");
    fs::write(&other, b"other").unwrap();
    fs::rename(&other, path).unwrap();
    assert!(environment.write_own(path, b"two", true, made).is_err());
    assert_eq!(fs::read(path).unwrap(), b"other");
    // Nor is a link put there.
    fs::remove_file(path).unwrap();
    let target = root.join("target.txt");
    fs::write(&target, b"").unwrap();
    symlink(&target, path).unwrap();
    assert!(environment.write_own(path, b"three", true, made).is_err());
    assert_eq!(fs::read(&target).unwrap(), b"");
}

#[test]
fn os_path_metadata_and_json_subclasses_match_cpython() {
    // Sizes and times come from the file's metadata, samefile compares
    // device and inode through links, ismount resolves `..` as the system
    // does, and a defaultdict is written as the dict it is. The expected
    // output is CPython's.
    let root = directory("metadata");
    std::fs::write(
        root.join("main.py"),
        r#"
import collections, json, os
f, g = 'f.txt', 'link'
with open(f, 'w') as h:
    h.write('x' * 1234)
os.symlink(f, g)
print(os.path.getsize(f), os.path.getsize('.') > 0, os.path.islink(g), os.path.islink(f), os.readlink(g))
print(os.path.samefile(f, g), os.path.samefile(f, './f.txt'), os.path.samefile(f, 'main.py'))
st = os.stat(f)
print(st.st_size, st.st_ino != 0, os.path.getatime(f) == st.st_atime, os.path.getctime(f) == st.st_ctime)
print(os.path.ismount('/'), os.path.ismount('//'), os.path.ismount('/missing/..'), os.path.ismount('.'), os.path.ismount(g))
try:
    os.path.getsize('nope')
except OSError as e:
    print(type(e).__name__, e.errno)
d = collections.defaultdict(list)
d['//resources/js/*'].append('./a/*')
print(json.dumps(d, indent=2))
"#,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "1234 True True False f.txt\nTrue True False\n1234 True True True\n\
         True True False False False\nFileNotFoundError 2\n\
         {\n  \"//resources/js/*\": [\n    \"./a/*\"\n  ]\n}\n"
    );
}

#[test]
fn pathlib_matches_cpython() {
    // CPython's own pathlib, with the interpreter's os, glob and fnmatch
    // under it: pure path operations, path-like arguments to os and open,
    // and globbing. The expected output is CPython's.
    let root = directory("pathlib");
    std::fs::write(
        root.join("main.py"),
        r#"
import os
from pathlib import Path, PurePosixPath, PurePath
p = Path("/a/b/c.d.ts")
print(p, p.name, p.stem, p.suffix, p.suffixes, p.parent, p.parts)
print([str(x) for x in p.parents])
print(p.with_suffix(".js"), p.with_name("x.y"), p.with_stem("q"))
print(p.relative_to("/a"), p.is_absolute(), Path("x/y").is_absolute())
print(Path("a") / "b" / "c", PurePosixPath("a//b/./c"), PurePath("a/b").as_posix())
print(p.match("*.ts"), p.match("b/*.ts"), p.match("/x/*"))
print(os.fspath(Path("q")), str(Path("a/../b")), repr(Path("a/b")))
print(Path("a/b") == Path("a/b"), Path("a") < Path("b"), hash(Path("a")) == hash(Path("a")))
d = Path(os.getcwd()) / "plt_tmp"
d.mkdir(exist_ok=True)
(d / "f.txt").write_text("hello")
print((d / "f.txt").read_text(), (d / "f.txt").exists(), (d / "f.txt").is_file(), d.is_dir())
print(sorted(x.name for x in d.iterdir()))
print(sorted(x.name for x in d.glob("*.txt")))
print(Path("a/b/c").relative_to(Path("a")).as_posix())
print(Path("x.tar.gz").suffixes, Path(".bashrc").suffix, Path("/").name, Path("").parts)
print(Path("/a/b").joinpath("c", "d"), Path("a").absolute().is_absolute())
(d / "f.txt").unlink()
d.rmdir()
print(d.exists())
"#,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r#"/a/b/c.d.ts c.d.ts c.d .ts ['.d', '.ts'] /a/b ('/', 'a', 'b', 'c.d.ts')
['/a/b', '/a', '/']
/a/b/c.d.js /a/b/x.y /a/b/q.ts
b/c.d.ts True False
a/b/c a/b/c a/b
True True False
q a/../b PosixPath('a/b')
True True True
hello True True True
['f.txt']
['f.txt']
b/c
['.tar', '.gz']   ()
/a/b/c/d True
False
"#
    );
}

#[test]
fn path_queries_follow_links_as_cpython_does() {
    // os.path and pathlib queries take Path objects, lstat and lexists do
    // not follow links, realpath does (strict raising for what is not
    // there), and operator's functions do not bind as methods. The
    // expected output is CPython's.
    let root = directory("links");
    std::fs::write(root.join("main.py"), r#"import os, operator
from pathlib import Path
class Joiner:
    join = operator.add
print(Joiner().join("a", "b"), operator.add.__name__)
os.makedirs("root/sub", exist_ok=True)
print(sorted(str(p) for p in Path("root").glob("*/")))
open("existing.txt", "w").close()
print(os.path.exists(Path("existing.txt")), os.path.isfile(Path("existing.txt")))
try:
    Path("absent").resolve(strict=True)
except FileNotFoundError:
    print("FileNotFoundError")
os.symlink("existing.txt", "link")
os.symlink("nothing", "dangling")
print(Path("link").is_symlink(), Path("existing.txt").is_symlink(), Path("dangling").is_symlink())
print(Path("dangling").exists(), Path("dangling").exists(follow_symlinks=False), os.path.lexists("dangling"))
print(os.path.realpath("link") == os.path.realpath("existing.txt"), os.path.realpath("dangling") == os.path.realpath("nothing"))
print(os.lstat("link").st_mode == 0o120777, os.stat("link").st_mode == os.stat("existing.txt").st_mode)
"#).unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r#"ab add
['root/sub']
True True
FileNotFoundError
True False True
False True True
True True
True True
"#
    );
}

#[test]
fn path_touch_and_walk_run_as_cpython_does() {
    // Path.touch makes a file or bumps its time (os.utime), refusing an
    // existing one without exist_ok; Path.walk lists a link to a directory
    // with the files unless it follows links, and os.walk goes bottom up
    // when asked. The expected output is CPython's.
    let root = directory("touch-walk");
    std::fs::write(
        root.join("main.py"),
        r#"import os
from pathlib import Path
Path("new.txt").touch()
print(Path("new.txt").is_file())
os.utime("new.txt", (1000, 2000))
print(int(os.stat("new.txt").st_mtime))
Path("new.txt").touch()
print(os.stat("new.txt").st_mtime > 2000)
try:
    Path("new.txt").touch(exist_ok=False)
except FileExistsError:
    print("FileExistsError")
os.makedirs("top/a")
open("top/a/f", "w").close()
os.symlink("a", "top/l")
for p, dirs, files in Path("top").walk():
    print(p, sorted(dirs), sorted(files))
# Directory order is the file system's, so the entries are sorted.
for p, dirs, files in sorted(Path("top").walk(follow_symlinks=True)):
    print(p, sorted(dirs), sorted(files))
print([p for p, d, f in os.walk("top", topdown=False)])
errors = []
list(os.walk("missing", onerror=errors.append))
print([type(e).__name__ for e in errors])
os.makedirs("b/dir")
open("b/file", "w").close()
os.makedirs("a")
os.symlink(os.path.abspath("b/dir"), "a/link")
print(os.path.realpath("a/link/../file") == os.path.abspath("b/file"))
print(Path("a/link/../file").resolve(strict=True) == Path("b/file").absolute())
print(os.stat("top/l", follow_symlinks=0).st_mode == 0o120777)
g = globals()
later = 3
print(g["later"], g is globals())
g["put"] = 4
print(put)
del later
print("later" in g)
Path("private").touch(mode=0o600)
print(oct(os.stat("private").st_mode & 0o777))
for bad in [dict(times=(1, 2), ns=(1, 2)), dict(times=(float("nan"), 0))]:
    try:
        os.utime("private", **bad)
    except ValueError:
        print("ValueError")
"#,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r#"True
2000
True
FileExistsError
top ['a'] ['l']
top/a [] ['f']
top ['a', 'l'] []
top/a [] ['f']
top/l [] ['f']
['top/a', 'top']
['FileNotFoundError']
True
True
True
3 True
4
False
0o600
ValueError
ValueError
"#
    );
}

#[test]
fn sequences_find_elements_by_their_equality() {
    // `in`, index, count and remove on lists and tuples compare through the
    // classes' `__eq__`, as mojom's `kind in PRIMITIVES` needs. The
    // expected output is CPython's.
    let root = directory("equality");
    std::fs::write(
        root.join("main.py"),
        r#"class Kind:
    def __init__(self, spec):
        self.spec = spec
    def __eq__(self, other):
        return type(self) == type(other) and self.spec == other.spec
    def __hash__(self):
        return hash(self.spec)
STRING, BOOL = Kind("s"), Kind("b")
PRIMITIVES = (STRING, BOOL)
listed = [STRING, BOOL, STRING]
s = Kind("s")
print(s in PRIMITIVES, s in listed, Kind("x") in PRIMITIVES, s not in listed)
print(listed.index(s), listed.count(s), PRIMITIVES.index(Kind("b")), PRIMITIVES.count(s))
listed.remove(Kind("b"))
print([k.spec for k in listed], listed.index(s, 1))
class Never:
    def __eq__(self, other):
        return False
n = Never()
print(n in [n], [n].count(n))
items = []
class Clears:
    def __eq__(self, other):
        items.clear()
        return True
items.append(Clears())
items.remove(1)
print(items)
items.append(Clears())
items.append(2)
print(2 in items, items)
"#,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r#"True True False False
0 2 1 1
['s', 's'] 1
True 1
[]
True []
"#
    );
}

#[test]
fn a_module_is_made_from_a_loader_as_grit_makes_one() {
    // grit's policy_json makes a module from a SourceLoader subclass through
    // importlib.util.spec_from_loader and module_from_spec. The expected
    // output is CPython's.
    let root = directory("loader");
    std::fs::write(root.join("main.py"), r#"import importlib.abc
import importlib.util
import os.path


class StringLoader(importlib.abc.SourceLoader):
    def __init__(self, data, dir):
        self.data = data
        self.dir = dir

    def get_data(self, path):
        return self.data

    def get_filename(self, fullname):
        return os.path.join(self.dir, fullname + ".py")


text = "def GetPolicyTemplates():\n    return {'policy_definitions': [1, 2], 'name': __name__}\n"
spec = importlib.util.spec_from_loader("policy_templates", loader=StringLoader(text, "/src/policy"))
print(spec.name, spec.origin, spec.parent, spec.submodule_search_locations)
module = importlib.util.module_from_spec(spec)
print(module.__name__, module.__file__, module.__package__)
exec(text, module.__dict__)
print(module.GetPolicyTemplates())
other = importlib.util.module_from_spec(spec)
spec.loader.exec_module(other)
print(other.GetPolicyTemplates()["policy_definitions"], spec.loader.is_package("policy_templates"))
print(isinstance(spec.loader, importlib.abc.Loader), issubclass(StringLoader, importlib.abc.ExecutionLoader))
class PackageLoader(StringLoader):
    def get_filename(self, fullname):
        return os.path.join(self.dir, "__init__.py")
pkg = importlib.util.spec_from_loader("pkg", PackageLoader("", "/app/pkg"))
print(pkg.submodule_search_locations, importlib.util.module_from_spec(pkg).__path__)
class Virtual:
    def create_module(self, spec):
        return None
    def exec_module(self, module):
        pass
virtual = importlib.util.module_from_spec(importlib.util.spec_from_loader("virtual", Virtual(), origin="generated"))
print(virtual.__spec__.origin, hasattr(virtual, "__file__"))
class Incomplete:
    def exec_module(self, module):
        pass
try:
    importlib.util.module_from_spec(importlib.util.spec_from_loader("m", Incomplete()))
except ImportError:
    print("ImportError")
latin = StringLoader('# -*- coding: latin-1 -*-\r\nNAME = "caf\xe9"\r\n'.encode("latin-1"), "/src")
print(repr(latin.get_source("latin")))
"#).unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r#"policy_templates /src/policy/policy_templates.py  None
policy_templates /src/policy/policy_templates.py 
{'policy_definitions': [1, 2], 'name': 'policy_templates'}
[1, 2] False
True True
['/app/pkg'] ['/app/pkg']
generated False
ImportError
'# -*- coding: latin-1 -*-\nNAME = "café"\n'
"#
    );
}

#[test]
fn a_spec_is_made_for_a_source_file_as_cpython_makes_one() {
    // importlib.util.spec_from_file_location picks the source loader, makes a
    // relative location absolute, and decode_source reads declarations as
    // tokenize does. The expected output is CPython's.
    let root = directory("file_spec");
    std::fs::create_dir_all(root.join("pkg")).unwrap();
    std::fs::write(root.join("main.py"), r##"import importlib.abc
import importlib.util
import os
open("sample.py", "w").write("V = 5\n")
open("data.txt", "w").write("V = 5\n")
open("pkg/__init__.py", "w").write("V = 7\n")
here = os.getcwd()
spec = importlib.util.spec_from_file_location("sample", "sample.py")
print(type(spec.loader).__name__, spec.origin == os.path.join(here, "sample.py"))
mod = importlib.util.module_from_spec(spec)
spec.loader.exec_module(mod)
print(mod.V, mod.__file__ == os.path.join(here, "sample.py"))
print(importlib.util.spec_from_file_location("data", "data.txt"))
os.makedirs("real/inner")
os.makedirs("local")
os.symlink(os.path.join(here, "real", "inner"), "local/alias")
open("real/x.py", "w").write("V = 9\n")
open("local/x.py", "w").write("V = 1\n")
spec = importlib.util.spec_from_file_location("lx", "./local/alias/../x.py")
mod = importlib.util.module_from_spec(spec)
spec.loader.exec_module(mod)
print(spec.origin == os.path.join(here, "local/alias/../x.py"), mod.V)
spec = importlib.util.spec_from_file_location("pkg", "pkg/__init__.py")
print(spec.submodule_search_locations == [os.path.join(here, "pkg")], spec.loader.is_package("pkg"))
class Named(importlib.abc.Loader):
    def get_filename(self, fullname):
        return "/app/x.py"
spec = importlib.util.spec_from_loader("x", Named(), origin="custom")
print(spec.origin, hasattr(importlib.util.module_from_spec(spec), "__file__"))
for src in [b'# coding: iso-latin-1\nx = "\xe9"\n', b'\xef\xbb\xbf# coding: latin-1\nx = 1\n',
            b'\xef\xbb\xbf# coding: utf-8\nx = 1\n', b'# coding: bogus\n',
            b'x = 1\n# coding: latin-1\n', b'#!/bin/sh\n# vim: set fileencoding=latin-1 :\nx = "\xe9"\n']:
    class Bytes(importlib.abc.SourceLoader):
        def get_data(self, path):
            return src
        def get_filename(self, fullname):
            return "/src/m.py"
    try:
        print(repr(Bytes().get_source("m")))
    except SyntaxError as e:
        print("SyntaxError", e)
"##).unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r##"SourceFileLoader True
5 True
None
True 9
True True
custom False
'# coding: iso-latin-1\nx = "é"\n'
SyntaxError encoding problem: utf-8
'# coding: utf-8\nx = 1\n'
SyntaxError unknown encoding: bogus
'x = 1\n# coding: latin-1\n'
'#!/bin/sh\n# vim: set fileencoding=latin-1 :\nx = "é"\n'
"##
    );
}

#[test]
fn a_traceback_goes_through_the_imports_it_was_raised_under() {
    // As CPython's does, the traceback names each import the error left
    // through, not only the line that raised it.
    let root = directory("import-trace");
    std::fs::create_dir_all(root.join("pkg")).unwrap();
    std::fs::write(root.join("main.py"), "import pkg.b\n").unwrap();
    std::fs::write(root.join("pkg/__init__.py"), "").unwrap();
    std::fs::write(root.join("pkg/b.py"), "x = 1\nimport pkg.c\n").unwrap();
    std::fs::write(root.join("pkg/c.py"), "\n\nimport nothere_mod\n").unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    let lines: Vec<&str> = run.stderr.lines().collect();
    assert_eq!(lines.len(), 5, "{}", run.stderr);
    assert!(lines[1].ends_with("main.py\", line 1"), "{}", run.stderr);
    assert!(lines[2].ends_with("b.py\", line 2"), "{}", run.stderr);
    assert!(lines[3].ends_with("c.py\", line 3"), "{}", run.stderr);
}

#[test]
fn json_has_its_encoder_and_decoder_classes() {
    // grit encodes with json.JSONEncoder(ensure_ascii=False); subclasses
    // override default, and decoding errors are JSONDecodeError. The
    // expected output is CPython's.
    let root = directory("json-classes");
    std::fs::write(
        root.join("main.py"),
        r#"import json
from json import JSONEncoder

encoder = JSONEncoder(ensure_ascii=False)
print(encoder.encode("héllo"), encoder.encode({"a": [1, 2.5, None, True]}))
print(JSONEncoder().encode("héllo"))
print(json.dumps({"b": 1, "a": 2}, sort_keys=True, indent=2))
print(json.dumps([1, 2], separators=(",", ":")))


class SetEncoder(json.JSONEncoder):
    def default(self, o):
        if isinstance(o, set):
            return sorted(o)
        return super().default(o)


print(json.dumps({"s": {3, 1, 2}}, cls=SetEncoder))
print(json.dumps({"s": {3, 1}}, default=sorted))
try:
    json.dumps({"s": object()})
except TypeError as e:
    print("TypeError", e)
try:
    json.loads("{bad")
except json.JSONDecodeError as e:
    print("JSONDecodeError", isinstance(e, ValueError))
print(json.loads('{"x": [1, {"y": "z"}]}'), json.JSONDecoder().decode("[1]"))
print("".join(encoder.iterencode([1, "é"])))
"#,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r#""héllo" {"a": [1, 2.5, null, true]}
"h\u00e9llo"
{
  "a": 2,
  "b": 1
}
[1,2]
{"s": [1, 2, 3]}
{"s": [1, 3]}
TypeError Object of type object is not JSON serializable
JSONDecodeError True
{'x': [1, {'y': 'z'}]} [1]
[1, "é"]
"#
    );
}

#[test]
fn importing_a_missing_name_is_an_import_error() {
    let root = directory("import-name");
    std::fs::write(
        root.join("main.py"),
        "try:\n    from json import NoSuchThing\nexcept ImportError as e:\n    print(type(e).__name__, e)\n",
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "ImportError cannot import name 'NoSuchThing' from 'json' (<frozen json>)\n"
    );
}

#[test]
fn a_star_import_imports_the_submodules_all_lists() {
    // As CPython's: a package's `__all__` may list submodules not imported
    // yet, which `from package import *` imports before it reads any name,
    // so a later submodule may set an earlier name, or add to the list. A
    // listed name that is neither an attribute nor a submodule is an
    // AttributeError, and `None` in `sys.modules` for a listed submodule
    // halts the import. A module that puts `None` there itself is `None`
    // to the import that loads it, and halts the next; a star import of it
    // is an ImportError, and a package that does so has no submodules. A
    // module's own `__getattr__` may add to `__all__` as names are read
    // (`dyn` is no package, so only the reading of names sees it grow).
    let root = directory("star-submodules");
    for package in ["pkg", "bad", "late", "held", "grow", "pkg/disabled"] {
        std::fs::create_dir_all(root.join(package)).unwrap();
    }
    let files = [
        ("pkg/__init__.py", "__all__ = ['tools']\n"),
        ("pkg/tools.py", "X = 1\n"),
        ("bad/__init__.py", "__all__ = ['absent']\n"),
        (
            "late/__init__.py",
            "__all__ = ['settings', 'defaults']\nsettings = 'before'\n",
        ),
        ("late/defaults.py", "import late\nlate.settings = 'ready'\n"),
        ("held/__init__.py", "__all__ = ['gone']\n"),
        ("grow/__init__.py", "__all__ = ['first']\n"),
        (
            "grow/first.py",
            "import grow\ngrow.__all__.append('second')\n",
        ),
        ("grow/second.py", "Y = 2\n"),
        (
            "pkg/selfnone.py",
            "import sys\nsys.modules[__name__] = None\n",
        ),
        (
            "pkg/selfstar.py",
            "import sys\nsys.modules[__name__] = None\n",
        ),
        (
            "pkg/disabled/__init__.py",
            "import sys\nsys.modules[__name__] = None\n",
        ),
        ("pkg/disabled/child.py", "print('child ran')\n"),
        (
            "dyn.py",
            "__all__ = ['a', 'b']\n\
             a = 1\n\
             def __getattr__(name):\n\
             \x20   if name == 'b':\n\
             \x20       __all__.append('c')\n\
             \x20       return 2\n\
             \x20   if name == 'c':\n\
             \x20       return 3\n\
             \x20   raise AttributeError(name)\n",
        ),
        (
            "main.py",
            "import sys\n\
             from pkg import *\n\
             print(tools.X)\n\
             try:\n    from bad import *\n\
             except AttributeError as e:\n    print(type(e).__name__, e)\n\
             from late import *\n\
             print(settings, defaults.__name__)\n\
             sys.modules['held.gone'] = None\n\
             try:\n    from held import *\n\
             except ImportError as e:\n    print(type(e).__name__, e, e.name)\n\
             from grow import *\n\
             print(first.__name__, second.Y)\n\
             from pkg import selfnone\n\
             print(selfnone)\n\
             try:\n    __import__('pkg.selfnone')\n\
             except ImportError as e:\n    print(type(e).__name__, e)\n\
             try:\n    from pkg.selfstar import *\n\
             except ImportError as e:\n    print(type(e).__name__, e)\n\
             try:\n    import pkg.disabled.child\n\
             except ImportError as e:\n    print(type(e).__name__, e, e.name)\n\
             from dyn import *\n\
             print(a, b, c)\n",
        ),
    ];
    for (path, text) in files {
        std::fs::write(root.join(path), text).unwrap();
    }
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "1\n\
         AttributeError module 'bad' has no attribute 'absent'\n\
         ready late.defaults\n\
         ModuleNotFoundError import of held.gone halted; None in sys.modules held.gone\n\
         grow.first 2\n\
         None\n\
         ModuleNotFoundError import of pkg.selfnone halted; None in sys.modules\n\
         ImportError from-import-* object has no __dict__ and no __all__\n\
         ModuleNotFoundError No module named 'pkg.disabled.child'; 'pkg.disabled' is not a package pkg.disabled.child\n\
         1 2 3\n"
    );
}

#[test]
fn unittest_runs_a_test_case_as_cpython_does() {
    // grit's tool modules import unittest; CPython's own runs here. The
    // expected output is CPython's.
    let root = directory("unittest-run");
    std::fs::write(
        root.join("main.py"),
        r#"import io
import unittest


class T(unittest.TestCase):
    def setUp(self):
        self.x = [1, 2]

    def test_ok(self):
        self.assertEqual(self.x, [1, 2])
        self.assertIn(2, self.x)
        with self.assertRaises(ZeroDivisionError):
            1 / 0

    def test_fail(self):
        self.assertTrue(False, "nope")

    @unittest.skip("later")
    def test_skip(self):
        pass


suite = unittest.TestLoader().loadTestsFromTestCase(T)
stream = io.StringIO()
result = unittest.TextTestRunner(stream=stream, verbosity=0).run(suite)
print(result.testsRun, len(result.failures), len(result.errors), len(result.skipped), result.wasSuccessful())
print(result.failures[0][0].id().split(".")[-1])
"#,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r#"3 1 0 1 False
test_fail
"#
    );
}

#[test]
fn classes_signals_and_causes_behave_as_cpython_says() {
    // What CPython's unittest leans on: object.__init__, abstract classes,
    // empty sets being false, NoneType, __init_subclass__, raise-from and
    // signal handlers. The expected output is CPython's.
    let root = directory("unittest-language");
    std::fs::write(
        root.join("main.py"),
        r#"import abc
import inspect
import signal
import traceback
import types


class Base:
    def __init__(self):
        super().__init__()
        self.ready = True


print(Base().ready, hasattr(object, "__init__"))


class Shape(abc.ABC):
    @abc.abstractmethod
    def area(self):
        pass


class Square(Shape):
    def area(self):
        return 4


print(inspect.isabstract(Shape), inspect.isabstract(Square), sorted(Shape.__abstractmethods__))
print(bool(set()), bool({1}), bool(frozenset()), "empty" if not set() else "full")
print(type(None).__name__, type(None) is types.NoneType, isinstance(None, type(None)))


class Registry:
    def __init_subclass__(cls, kind="plain", **kw):
        super().__init_subclass__(**kw)
        cls.kind = kind


class Plugin(Registry, kind="special"):
    pass


class Other(Plugin):
    pass


print(Plugin.kind, Other.kind, hasattr(Registry, "kind"))
try:
    try:
        {}["k"]
    except KeyError as k:
        raise ValueError("bad") from k
except ValueError as v:
    print(type(v.__cause__).__name__, v.__suppress_context__)
    print("".join(traceback.TracebackException(type(v), v, None).format_exception_only()), end="")
print(signal.getsignal(signal.SIGINT) is signal.default_int_handler)
seen = []
previous = signal.signal(signal.SIGUSR1, lambda n, f: seen.append(n))
signal.raise_signal(signal.SIGUSR1)
print(previous == signal.SIG_DFL, seen == [signal.SIGUSR1])
"#,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r#"True True
True False ['area']
False True False empty
NoneType True True
special plain False
KeyError True
ValueError: bad
True
True True
"#
    );
}

#[test]
fn standard_streams_are_text_streams_as_cpython_makes_them() {
    // grit reconfigures sys.stdout and sys.stderr before anything else;
    // files and streams answer what io's classes do. The expected output
    // is CPython's.
    let root = directory("standard-streams");
    std::fs::write(
        root.join("main.py"),
        r#"import io
import sys

sys.stdout.reconfigure(encoding="utf-8")
sys.stderr.reconfigure(encoding="utf-8", errors="replace")
print(sys.stdout.encoding, sys.stdout.errors, sys.stderr.errors, sys.stdout.mode, sys.stdin.mode)
print(sys.stdout.writable(), sys.stdout.readable(), sys.stdin.readable(), sys.stdin.writable())
print(isinstance(sys.stdout, io.StringIO), isinstance(sys.stdout, io.TextIOWrapper), isinstance(sys.stdout, io.IOBase))
print(type(sys.stdout).__name__, type(sys.stdout.buffer).__name__, sys.stdout.buffer.mode)
print(sys.__stdout__ is sys.stdout, sys.stdout.fileno(), sys.stdin.fileno())
try:
    sys.stdout.reconfigure(encoding="no-such-codec")
except LookupError as e:
    print("LookupError", e)
sys.stdout.flush()
sys.stdout.buffer.write("bytes ok\n".encode())
with open("f.txt", "w") as f:
    print(type(f).__name__, f.mode, f.encoding, isinstance(f, io.TextIOBase), isinstance(f, io.BufferedIOBase))
with open("f.txt", "rb") as f:
    print(type(f).__name__, f.mode, hasattr(f, "encoding"), isinstance(f, io.BufferedReader))
"#,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r#"utf-8 strict replace w r
True False True False
False True True
TextIOWrapper BufferedWriter wb
True 1 0
LookupError unknown encoding: no-such-codec
bytes ok
TextIOWrapper w utf-8 True False
BufferedReader rb False True
"#
    );
}

#[test]
fn json_classes_and_raise_from_behave_as_cpython_does() {
    // Review of the json classes, ABCMeta and raise-from. The expected
    // output is CPython 3.13's.
    let root = directory("json_review");
    std::fs::write(
        root.join("main.py"),
        r##"import abc
import json


def attempt(f):
    try:
        print(repr(f()))
    except Exception as e:
        print(type(e).__name__, e)


attempt(lambda: json.dumps(object(), default=lambda value: value))
loop = []
loop.append(loop)
attempt(lambda: json.dumps(loop))
attempt(lambda: json.dumps({"a": [1, 2], "b": [1, 2]}))
attempt(lambda: json.dumps(float("nan"), allow_nan=False))
attempt(lambda: json.JSONEncoder(allow_nan=False).encode([float("-inf")]))
attempt(lambda: json.dumps({(1, 2): 1}))
attempt(lambda: json.JSONEncoder(skipkeys=True).encode({(1, 2): 1, "a": 2}))


class K(str):
    pass


class N(int):
    pass


class F(float):
    pass


subclassed = {K("id"): 3, N(4): 5, F(1.5): 6}
attempt(lambda: json.dumps(subclassed))
attempt(lambda: json.dumps(subclassed, skipkeys=True))


class Same(str):
    def __hash__(self):
        return id(self)

    def __eq__(self, other):
        return self is other


class B(bytes):
    pass


attempt(lambda: json.dumps({Same("same"): 1, Same("same"): 2}))
attempt(lambda: json.dumps({1: "a", "1": "b"}))
attempt(lambda: json.dumps({10: 1, 2: 2, -1: 3}, sort_keys=True))
try:
    json.dumps({1: 1, "a": 2}, sort_keys=True)
except TypeError:
    print("TypeError")
attempt(lambda: json.dumps({B(b"a"): 1}))
attempt(lambda: json.dumps([1, [], {}, {"a": [1, {"b": 2}]}], indent="\t"))
attempt(lambda: json.dumps({"a": 1, "b": []}, indent=0))
attempt(lambda: json.dumps([1, 2], indent=2, separators=(", ", " = ")))
attempt(lambda: json.dumps({(1,): 1}, skipkeys=True, indent=2))
attempt(lambda: json.dumps("\x7f\x00\u00e9\U0001f600\u2028\"\\\b\f"))
attempt(lambda: json.dumps("\x7f\x00\u00e9", ensure_ascii=False) == '"\x7f\\u0000\u00e9"')
attempt(lambda: json.dumps([1e16, 1.0, -0.0, 1e-7, 10**30, float("inf")]))
attempt(lambda: json.dumps({1.5: 1, float("nan"): 2, None: 4, 2: 5, False: 6}))
attempt(lambda: json.JSONDecoder().raw_decode("1 2"))
attempt(lambda: json.JSONDecoder().raw_decode('xx{"a": [1]} tail', 2))
attempt(lambda: json.JSONDecoder(parse_int=lambda text: 7).decode("[123, 1.5]"))
attempt(lambda: json.loads("[1.5, 2]", parse_float=str))
attempt(lambda: json.loads('"a\\tb"', strict=False))
attempt(lambda: json.loads('"a\tb"', strict=False))
try:
    json.loads('"a\tb"')
except json.JSONDecodeError as e:
    # CPython's C scanner and its Python one word the message differently.
    print(e.msg.startswith("Invalid control character"), e.pos, e.colno)
attempt(lambda: json.loads("[NaN, -Infinity]", parse_constant=lambda c: c))
attempt(lambda: json.loads('{"a": 1}', object_pairs_hook=list))
for bad in ["[1, invalid]", '{"a": 1,\n "b": }', "[1] 2", ""]:
    try:
        json.loads(bad)
    except json.JSONDecodeError as e:
        print(e.msg, e.pos, e.lineno, e.colno, isinstance(e, ValueError))


class Base:
    def __init_subclass__(cls, flavor, **kw):
        super().__init_subclass__(**kw)
        cls.flavor = flavor


class Abstract(Base, abc.ABC, flavor="plain"):
    pass


class Derived(Abstract, flavor="sweet"):
    pass


print(Abstract.flavor, Derived.flavor)
for cause in (3, int, None, KeyError, KeyError("k")):
    try:
        raise ValueError("x") from cause
    except Exception as e:
        print(type(e).__name__, e, repr(e.__cause__))
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r##"ValueError Circular reference detected
ValueError Circular reference detected
'{"a": [1, 2], "b": [1, 2]}'
ValueError Out of range float values are not JSON compliant: nan
ValueError Out of range float values are not JSON compliant: -inf
TypeError keys must be str, int, float, bool or None, not tuple
'{"a": 2}'
'{"id": 3, "4": 5, "1.5": 6}'
'{"id": 3, "4": 5, "1.5": 6}'
'{"same": 1, "same": 2}'
'{"1": "a", "1": "b"}'
'{"-1": 3, "2": 2, "10": 1}'
TypeError
TypeError keys must be str, int, float, bool or None, not B
'[\n\t1,\n\t[],\n\t{},\n\t{\n\t\t"a": [\n\t\t\t1,\n\t\t\t{\n\t\t\t\t"b": 2\n\t\t\t}\n\t\t]\n\t}\n]'
'{\n"a": 1,\n"b": []\n}'
'[\n  1, \n  2\n]'
'{}'
'"\\u007f\\u0000\\u00e9\\ud83d\\ude00\\u2028\\"\\\\\\b\\f"'
True
'[1e+16, 1.0, -0.0, 1e-07, 1000000000000000000000000000000, Infinity]'
'{"1.5": 1, "NaN": 2, "null": 4, "2": 5, "false": 6}'
(1, 1)
({'a': [1]}, 12)
[7, 1.5]
['1.5', 2]
'a\tb'
'a\tb'
True 2 3
['NaN', '-Infinity']
[('a', 1)]
Expecting value 4 1 5 True
Expecting value 15 2 7 True
Extra data 4 1 5 True
Expecting value 0 1 1 True
plain sweet
TypeError exception causes must derive from BaseException None
TypeError exception causes must derive from BaseException None
ValueError x None
ValueError x KeyError()
ValueError x KeyError('k')
"##
    );
}

#[test]
fn code_page_1252_reads_and_writes_as_cpython_does() {
    // grit writes its C++ headers through codecs.getwriter("cp1252"), and
    // reads inputs with open(..., encoding="cp1252"). The expected output
    // is CPython's.
    let root = directory("cp1252");
    std::fs::write(
        root.join("main.py"),
        r##"import codecs
import io
text = "Price: €5 — “quoted” caf\xe9 Ÿ"
data = text.encode("cp1252")
print(data, data.decode("cp1252") == text, text.encode("windows-1252") == data)
print(codecs.lookup("windows_1252").name, codecs.lookup("1252").name)
for bad in ["☃", "\x81"]:
    try:
        bad.encode("cp1252")
    except UnicodeEncodeError as e:
        print("UnicodeEncodeError", e)
    print(bad.encode("cp1252", "replace"), bad.encode("cp1252", "ignore"), bad.encode("cp1252", "xmlcharrefreplace"))
try:
    b"a\x81".decode("cp1252")
except UnicodeDecodeError as e:
    print("UnicodeDecodeError", e)
print(repr(b"a\x81\x80".decode("cp1252", "replace")), repr(b"a\x81".decode("cp1252", "ignore")))
with open("out.h", "wb") as raw:
    writer = codecs.getwriter("cp1252")(raw)
    writer.writelines(["// © header\n", "#define X ™\n"])
print(open("out.h", "rb").read())
with open("out.h", encoding="cp1252") as f:
    print(repr(f.read()))
with open("w.txt", "w", encoding="cp1252") as f:
    f.write("€\n")
print(open("w.txt", "rb").read())
with open("bad.txt", "wb") as f:
    f.write(b"A\x81")
f = open("bad.txt", encoding="cp1252")
print("opened")
try:
    f.read(1)
except UnicodeDecodeError as e:
    print("UnicodeDecodeError", e)
try:
    open("bad.txt", "wb", errors="replace")
except ValueError as e:
    print("ValueError", e)
print(open("bad.txt", "rb").read())
import pathlib
pathlib.Path("p.txt").write_text("☃!", encoding="cp1252", errors="replace")
print(pathlib.Path("p.txt").read_bytes())
with open("r.txt", "w", encoding="cp1252") as f:
    f.reconfigure(encoding="utf-8")
    f.write("\xe9")
    print(f.encoding)
print(open("r.txt", "rb").read())
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r##"b'Price: \x805 \x97 \x93quoted\x94 caf\xe9 \x9f' True True
cp1252 cp1252
UnicodeEncodeError 'charmap' codec can't encode character '\u2603' in position 0: character maps to <undefined>
b'?' b'' b'&#9731;'
UnicodeEncodeError 'charmap' codec can't encode character '\x81' in position 0: character maps to <undefined>
b'?' b'' b'&#129;'
UnicodeDecodeError 'charmap' codec can't decode byte 0x81 in position 1: character maps to <undefined>
'a�€' 'a'
b'// \xa9 header\n#define X \x99\n'
'// © header\n#define X ™\n'
b'\x80\n'
opened
UnicodeDecodeError 'charmap' codec can't decode byte 0x81 in position 1: character maps to <undefined>
ValueError binary mode doesn't take an errors argument
b'A\x81'
b'?!'
utf-8
b'\xc3\xa9'
"##
    );
}

#[test]
fn keys_are_found_by_their_classes_hash_and_equality() {
    // grit's resource-id parser keys a dict by objects hashed as the
    // string they hold, and looks them up by the string. The expected
    // output is CPython's.
    let root = directory("hashed-keys");
    std::fs::write(
        root.join("main.py"),
        r##"class AV:
    def __init__(self, val):
        self.val = val
    def __hash__(self):
        return hash(self.val)
    def __eq__(self, other):
        return self.val == other
    def __repr__(self):
        return "AV(%r)" % (self.val,)


d = {AV("SRCDIR"): "../..", AV(3): "three"}
print(d["SRCDIR"], d[3], "SRCDIR" in d, AV("SRCDIR") in d, "x" in d, d.get("SRCDIR"))
print(AV("SRCDIR") == "SRCDIR", "SRCDIR" == AV("SRCDIR"), "SRCDIR" != AV("SRCDIR"))
d["SRCDIR"] = "changed"
print(len(d), d)
plain = {"a": 1}
print(plain[AV("a")], AV("a") in plain)
s = {AV(1), AV(2)}
s.add(1)
print(1 in s, 3 in s, len(s))
del d[3]
print(list(d), d.pop("SRCDIR"), d)


class Point:
    def __init__(self, x, y):
        self.x, self.y = x, y
    def __eq__(self, other):
        return isinstance(other, Point) and (self.x, self.y) == (other.x, other.y)
    def __hash__(self):
        return hash((self.x, self.y))


seen = {Point(1, 2): "a"}
print(seen[Point(1, 2)], Point(1, 2) in seen, Point(2, 1) in seen, len({Point(0, 0), Point(0, 0)}))


class NoHash:
    __hash__ = None
try:
    {NoHash(): 1}
except TypeError as e:
    print("TypeError", e)
a = {1: "x", AV(2): "y"}
b = {AV(1): "x", AV(2): "y"}
print(a == b, b[AV(1)], b[1], list(b))
t = {(AV("x"),): 7}
print(t[("x",)], ("x",) in t, t[(AV("x"),)])
u = {("x", 2): 8}
print(u[(AV("x"), 2)], (AV("x"), AV(2)) in u)
w = {AV(("x",)): 9}
print(w[("x",)], ("x",) in w)
t[("x",)] = 70
print(t, len(t))
v = {("x", 1): 8}
v[AV("x")] = 9
print(v[("x", 1)], v[AV("x")], len(v))
v2 = {AV("x"): 9}
v2[("x", 1)] = 8
print(v2[("x", 1)], v2["x"], len(v2))


class OnlyFloat:
    def __hash__(self):
        return hash(1.0)

    def __eq__(self, other):
        return isinstance(other, float) and other == 1.0


print({1.0: "hit"}[OnlyFloat()], OnlyFloat() in {1: "int"})
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r##"../.. three True True False ../..
True True False
2 {AV('SRCDIR'): 'changed', AV(3): 'three'}
1 True
True False 2
[AV('SRCDIR')] changed {}
a True False 1
TypeError unhashable type: 'NoHash'
True x x [AV(1), AV(2)]
7 True 7
8 True
9 True
{(AV('x'),): 70} 1
8 9 2
8 9 2
hit False
"##
    );
}

#[test]
fn a_class_docstring_is_its_doc() {
    // grit's exceptions build their message from the class's __doc__. The
    // expected output is CPython's.
    let root = directory("class-doc");
    std::fs::write(
        root.join("main.py"),
        r##""""The module's docstring."""


class Base(Exception):
    """A base exception that uses the class's docstring."""

    def __init__(self, msg=""):
        if len(msg):
            if self.__doc__:
                msg = self.__doc__ + ": " + msg
        else:
            msg = self.__doc__
        super().__init__(msg)


class Parsing(Base):
    """An error occurred parsing a GRD or XTB file."""


class Plain(Base):
    pass


class F:
    f"not {1} a docstring"


class Later:
    x = 1
    "not a docstring either"


print(Base.__doc__, Parsing().args, str(Parsing("bad")), Plain().args)
print(F.__doc__, Later.__doc__, Plain.__doc__, "__doc__" in Plain.__dict__)
try:
    raise Parsing("x.grd")
except Base as e:
    print(type(e).__name__, e)


def f():
    """Function doc."""


print(f.__doc__)


class FS:
    f"hello"


class P:
    ("hello")


class Cat:
    "a" "b"


class Copy:
    __doc__ = __doc__


class Seen:
    seen = __doc__


class Bytes:
    b"x"


print(FS.__doc__, P.__doc__, Cat.__doc__, Copy.__doc__, Seen.seen, Seen.__doc__, Bytes.__doc__)
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r##"A base exception that uses the class's docstring. ('An error occurred parsing a GRD or XTB file.',) An error occurred parsing a GRD or XTB file.: bad (None,)
None None None True
Parsing An error occurred parsing a GRD or XTB file.: x.grd
Function doc.
None hello ab The module's docstring. The module's docstring. None None
"##
    );
}

#[test]
fn sax_reports_text_in_the_pieces_expat_does() {
    let root = directory("sax_pieces");
    std::fs::write(
        root.join("main.py"),
        r##"import xml.sax
from xml.parsers import expat
from xml.dom import minidom
import xml.etree.ElementTree as ET


class H(xml.sax.ContentHandler):
    def __init__(self):
        xml.sax.ContentHandler.__init__(self)
        self.seen = []

    def characters(self, c):
        self.seen.append(c)

    def startElement(self, name, attrs):
        self.seen.append("<" + name + ">")


doc = (b"<a>\n  Save &#36;50 &amp; more &lt;x&gt; caf\xc3\xa9\r\n"
       b"  next]] line\rcr <b>in</b>tail<![CDATA[x]y\nz]]]>"
       b"after &#x10000;&quot;\n</a>")
h = H()
xml.sax.parseString(doc, h)
print(h.seen)
seen = []
p = expat.ParserCreate()
p.CharacterDataHandler = seen.append
p.Parse(doc, True)
print(seen == [c for c in h.seen if c not in ("<a>", "<b>")])
print(repr(ET.fromstring(doc).text))
print(repr(minidom.parseString(doc).documentElement.firstChild.data))
doc2 = (b'<!DOCTYPE a [<!ENTITY price "&#36;"><!ENTITY x "a\nb&#13;c">]>'
        b'<a>Save &price;50&#13;&x;q</a>')
h = H()
xml.sax.parseString(doc2, h)
print(h.seen)
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r##"['<a>', '\n', '  Save ', '$', '50 ', '&', ' more ', '<', 'x', '>', ' café', '\n', '  next]] line', '\n', 'cr ', '<b>', 'in', 'tail', 'x', ']y', '\n', 'z', ']', 'after ', '𐀀', '"', '\n']
True
'\n  Save $50 & more <x> café\n  next]] line\ncr '
'\n  Save $50 & more <x> café\n  next]] line\ncr '
['<a>', 'Save ', '$', '50', '\r', 'a', '\n', 'b\rc', 'q']
"##
    );
}

#[test]
fn a_dicts_keys_never_hide_its_methods() {
    let root = directory("dict_keys");
    std::fs::write(
        root.join("main.py"),
        r##"import pickle


d = {'items': [1], 'keys': 2, 'get': 3}
print(list(d.items()), list(d.keys()), d.get('x', 9))


class Node:
    def __init__(self):
        self.items = [1, 2]
        self.copy = 'c'


n = Node()
print(list(n.__dict__.items()), vars(n) is n.__dict__)


def f(**kw):
    return sorted(kw.items())


print(f(items=1, keys=2))
print(list(dict(items=3).items()), {**{'get': 1}}.get('get'))
print({'copy': 1}.copy().copy(), {k: v for k, v in [('pop', 1)]}.pop('pop'))
back = pickle.loads(pickle.dumps(n))
print(type(back).__name__, back.items, back.copy)
from types import SimpleNamespace
ns = SimpleNamespace({'x': 1, 'items': 5}, y=2)
print(ns.x, ns.y, ns.items, 'x' in dir({'x': 1}), 'get' in dir({}))
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r##"[('items', [1]), ('keys', 2), ('get', 3)] ['items', 'keys', 'get'] 9
[('items', [1, 2]), ('copy', 'c')] True
[('items', 1), ('keys', 2)]
[('items', 3)] 1
{'copy': 1} 1
Node [1, 2] c
1 2 5 False True
"##
    );
}

#[cfg(unix)]
#[test]
fn chmod_sets_a_files_permission_bits() {
    let root = directory("chmod_bits");
    std::fs::write(
        root.join("main.py"),
        r##"import os, stat, shutil
os.makedirs("d", exist_ok=True)
with open("d/in.rlib", "w") as f:
    f.write("rlib")
os.chmod("d/in.rlib", 0o444)
print(oct(stat.S_IMODE(os.stat("d/in.rlib").st_mode)))
shutil.copy("d/in.rlib", "d/out.rlib")
print(oct(stat.S_IMODE(os.stat("d/out.rlib").st_mode)), open("d/out.rlib").read())
st = os.stat("d/out.rlib")
os.chmod("d/out.rlib", st.st_mode | stat.S_IWUSR)
print(oct(stat.S_IMODE(os.stat("d/out.rlib").st_mode)))
shutil.copy("d/in.rlib", "d/out.rlib")
print(oct(stat.S_IMODE(os.stat("d/out.rlib").st_mode)))
try:
    os.chmod("d/missing", 0o644)
except FileNotFoundError as e:
    print(type(e).__name__, e.errno, e.filename)
try:
    os.chmod("d/in.rlib", "x")
except TypeError as e:
    print(e)
os.chmod("d/in.rlib", 0o644)
os.chmod("d/out.rlib", 0o644)
shutil.rmtree("d")
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r##"0o444
0o444 rlib
0o644
0o444
FileNotFoundError 2 d/missing
'str' object cannot be interpreted as an integer
"##
    );
}

#[test]
fn optparse_is_cpythons() {
    let root = directory("optparse_cpython");
    std::fs::write(
        root.join("main.py"),
        r##"import optparse, sys
parser = optparse.OptionParser()
parser.set_usage("""Concatenate several files into one.
    Equivalent to: cat file1 ... > target.""")
(_options, args) = parser.parse_args()
print(args)
p = optparse.OptionParser(usage="%prog [options] x", prog="tool")
p.add_option("-o", "--output", dest="output", default="out.txt", help="where")
p.add_option("-v", action="store_true", dest="verbose")
p.add_option("-n", type="int", dest="n", default=3)
p.add_option("-D", action="append", dest="defines", default=[])
p.set_defaults(mode="fast")
o, a = p.parse_args(["-v", "-n", "7", "-D", "A", "-DB", "--output=x", "rest"])
print(o.output, o.verbose, o.n, o.defines, o.mode, a)
print(p.format_help())
try:
    p.parse_args(["-n", "x"])
except SystemExit as e:
    print("exit", e.code)
for args in [(), (3,), ("bye", 1)]:
    try:
        raise SystemExit(*args)
    except SystemExit as e:
        print(repr(e.code))
import sys
try:
    sys.exit("msg")
except SystemExit as e:
    print(e.code)
q = optparse.OptionParser()
q.add_option("-i", type=int, dest="i")
q.add_option("-s", type=str, dest="s")
q.add_option("-f", type=float, dest="f")
o, _ = q.parse_args(["-i", "3", "-s", "x", "-f", "1.5"])
print(o.i, o.s, o.f, isinstance(int, type), isinstance(len, type))
class Width(int):
    pass
print(repr("%*s|%-*s|%.*f|%*.*f|%*d" % (4, "a", 3, "b", 2, 3.14159, 7, 1, 2.5, Width(4), 7)))
print(repr("%*s|" % (-4, "a")), repr("%.*s" % (Width(2), "abcdef")))
class Box:
    pass
box = Box()
box.__dict__["$value"] = 4
try:
    "%*s" % (box, "x")
except TypeError as e:
    print("TypeError")
print(type(int) is type, type(str).__name__, type(len) is type)
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &["one".to_string(), "two".to_string()],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(
        run.stderr,
        r##"Usage: tool [options] x

tool: error: option -n: invalid integer value: 'x'
"##
    );
    assert_eq!(
        run.stdout,
        r##"['one', 'two']
x True 7 ['A', 'B'] fast ['rest']
Usage: tool [options] x

Options:
  -h, --help            show this help message and exit
  -o OUTPUT, --output=OUTPUT
                        where
  -v                    
  -n N                  
  -D DEFINES            

exit 2
None
3
('bye', 1)
msg
3 x 1.5 True False
'   a|b  |3.14|    2.5|   7'
'a   |' 'ab'
TypeError
True type False
"##
    );
}

#[test]
fn a_double_dash_ends_the_options_as_in_cpython() {
    let root = directory("argparse_dash");
    std::fs::write(
        root.join("main.py"),
        r##"import argparse
parser = argparse.ArgumentParser("run_cxxbridge.py")
parser.add_argument("--exe", required=True)
parser.add_argument("--cc", required=True)
parser.add_argument("--header", required=True)
parser.add_argument('--rustc-print-cfg-path', required=True)
parser.add_argument('args', metavar='args', nargs='+')
argv = ["--exe", "x", "--header", "a.h", "--cc", "a.cc", "--rustc-print-cfg-path", "p.txt",
        "--", "--edition=2024", "-Dwarnings", "--cfg", 'cr="1"', "-g",
        "RUSTFLAGS_SEPARATOR", "../../url/mojom.rs", "--cxx-impl-annotations",
        '__attribute__((visibility("default")))']
print(vars(parser.parse_args(argv)))
p2 = argparse.ArgumentParser()
p2.add_argument("--cfg", action="append")
n, e = p2.parse_known_args(["--edition=2024", "-Dwarnings", "--cfg", 'cr="1"', "-g", "--cfg", "b"])
print(vars(n), e)
p3 = argparse.ArgumentParser()
p3.add_argument("--output")
n, e = p3.parse_known_args(["--output", "x", "--", "-a", "--b"])
print(vars(n), e)
p4 = argparse.ArgumentParser()
p4.add_argument("first")
p4.add_argument("--x")
n, e = p4.parse_known_args(["a", "--", "--x", "b"])
print(vars(n), e)
p5 = argparse.ArgumentParser()
p5.add_argument("--x")
p5.add_argument("rest", nargs="*")
print(vars(p5.parse_args(["--x", "1", "--", "-q", "--", "r"])))
p6 = argparse.ArgumentParser()
p6.add_argument("a")
p6.add_argument("--x")
for argv in (["a", "--x", "v", "--", "z"], ["a", "--unk", "--", "z"], ["a", "--x", "v", "--"]):
    n, e = p6.parse_known_args(argv)
    print(vars(n), e)
p6.add_argument("b")
n, e = p6.parse_known_args(["a", "--x", "v", "--", "b", "z"])
print(vars(n), e)
for given, argvs in [
    ((), (["--", "run"], ["run", "--", "--x"])),
    (("a",), (["--", "run"], ["q", "--", "run"], ["q", "--x", "v", "--", "run"])),
]:
    p7 = argparse.ArgumentParser()
    for name in given:
        p7.add_argument(name)
    p7.add_argument("--x")
    sub = p7.add_subparsers(dest="cmd")
    sub.add_parser("run").add_argument("rest", nargs="*")
    for argv in argvs:
        n, e = p7.parse_known_args(argv)
        print(vars(n), e)
p8 = argparse.ArgumentParser()
p8.add_subparsers(dest=argparse.SUPPRESS).add_parser("run")
print(vars(p8.parse_args([])), vars(p8.parse_args(["run"])))
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r##"{'exe': 'x', 'cc': 'a.cc', 'header': 'a.h', 'rustc_print_cfg_path': 'p.txt', 'args': ['--edition=2024', '-Dwarnings', '--cfg', 'cr="1"', '-g', 'RUSTFLAGS_SEPARATOR', '../../url/mojom.rs', '--cxx-impl-annotations', '__attribute__((visibility("default")))']}
{'cfg': ['cr="1"', 'b']} ['--edition=2024', '-Dwarnings', '-g']
{'output': 'x'} ['--', '-a', '--b']
{'first': 'a', 'x': None} ['--x', 'b']
{'x': '1', 'rest': ['-q', '--', 'r']}
{'a': 'a', 'x': 'v'} ['--', 'z']
{'a': 'a', 'x': None} ['--unk', '--', 'z']
{'a': 'a', 'x': 'v'} ['--']
{'a': 'a', 'x': 'v', 'b': 'b'} ['z']
{'x': None, 'cmd': 'run', 'rest': []} []
{'x': None, 'cmd': 'run', 'rest': ['--x']} []
{'a': 'run', 'x': None, 'cmd': None} []
{'a': 'q', 'x': None, 'cmd': 'run', 'rest': []} []
{'a': 'q', 'x': 'v', 'cmd': 'run', 'rest': []} []
{} {}
"##
    );
}

#[test]
fn files_read_seek_and_tell_as_cpythons_do() {
    let root = directory("seek_tell");
    std::fs::write(root.join("flags.txt"), "--\n-Copt-level=3\n--cfg\nx\n").unwrap();
    std::fs::write(root.join("u.txt"), "h\u{e9}llo\nw\n").unwrap();
    std::fs::write(
        root.join("main.py"),
        r##"import os
os.chdir(os.path.dirname(os.path.abspath(__file__)))
env = {}
with open("flags.txt") as flags:
    for flag in flags:
        if "-Copt-level" in flag:
            (_, opt) = flag.split("=")
            env["OPT_LEVEL"] = opt.rstrip()
    print(flags.tell())
    print(flags.seek(0))
    env["CARGO_ENCODED_RUSTFLAGS"] = '\x1f'.join(flags.readlines())
print(env)
with open("u.txt") as f:
    print(repr(f.readline()), f.tell())
    print(f.seek(0, 2), repr(f.read()))
    f.seek(1)
    print(repr(f.read(2)), f.tell())
    for bad in [(-1, 0), (1, 1), (1, 2), (0, 3)]:
        try:
            f.seek(*bad)
        except (OSError, ValueError) as e:
            print(isinstance(e, OSError), e)
    print(f.seek(0, 1), f.tell())
with open("u.txt", "rb") as f:
    print(f.read(3), f.tell())
    print(f.seek(-2, 2), f.read())
    print(f.seek(-1, 1), f.read())
    print(f.seek(100), f.read())
    try:
        f.seek(-1)
    except OSError as e:
        print(isinstance(e, OSError), e)
for mode in ["rb", "r"]:
    with open("u.txt", mode) as f:
        print(f.seek(100), f.tell(), repr(f.read()), f.tell())
        print(f.seek(0, 1), f.seek(0, 2))
with open("u.txt", "rb") as f:
    f.seek(100)
    print(f.seek(-90, 1), f.read())
    try:
        f.seek(2**63)
    except ValueError as e:
        print(type(e).__name__, e)
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r##"25
0
{'OPT_LEVEL': '3', 'CARGO_ENCODED_RUSTFLAGS': '--\n\x1f-Copt-level=3\n\x1f--cfg\n\x1fx\n'}
'héllo\n' 7
9 ''
'él' 4
False negative seek position -1
True can't do nonzero cur-relative seeks
True can't do nonzero end-relative seeks
False invalid whence (3, should be 0, 1 or 2)
4 4
b'h\xc3\xa9' 3
7 b'w\n'
8 b'\n'
100 b''
True [Errno 22] Invalid argument
100 100 b'' 100
100 9
100 100 '' 100
100 9
10 b''
ValueError cannot fit 'int' into an offset-sized integer
"##
    );
}

/// A text file whose decoding replaced bytes has no byte places to give,
/// so `tell` and `seek` refuse (as not done here) rather than count wrongly.
#[test]
fn text_places_refuse_when_inexact_and_survive_reconfigure() {
    let root = directory("seek_inexact");
    std::fs::write(root.join("bad.txt"), b"a\xffb\n").unwrap();
    std::fs::write(root.join("abc.txt"), "abc").unwrap();
    std::fs::write(root.join("l1.txt"), b"\xc3\xa9z").unwrap();
    std::fs::write(root.join("u1.txt"), b"a\xc3\xa9z").unwrap();
    std::fs::write(root.join("ff.txt"), b"a\xffb").unwrap();
    std::fs::write(
        root.join("main.py"),
        r##"import os
os.chdir(os.path.dirname(os.path.abspath(__file__)))
with open("bad.txt", errors="replace") as f:
    print(repr(f.readline()))
    for call in [f.tell, lambda: f.seek(0)]:
        try:
            call()
        except NotImplementedError:
            print("refused")
with open("bad.txt", "rb") as f:
    print(f.read(2), f.tell())
for at in (100, 1, 0):
    with open("abc.txt", encoding="utf-8") as f:
        f.seek(at)
        f.reconfigure(encoding="latin1")
        print(at, f.tell(), repr(f.read()), f.tell())
for name, enc, at, new in (
    ("l1.txt", "latin-1", 1, "utf-8"),
    ("u1.txt", "utf-8", 1, "ascii"),
    ("u1.txt", "utf-8", 3, "latin-1"),
    ("u1.txt", "latin-1", 2, "utf-8"),
):
    with open(name, encoding=enc) as f:
        f.seek(at)
        f.reconfigure(encoding=new)
        try:
            print(repr(f.read()), f.tell())
        except UnicodeDecodeError as e:
            print(type(e).__name__)
with open("ff.txt", encoding="latin-1") as f:
    f.seek(2)
    f.reconfigure(encoding="utf-8")
    print(f.tell(), repr(f.read()), f.tell(), f.seek(2), repr(f.read()))
with open("u1.txt", encoding="latin-1") as f:
    f.seek(2)
    f.reconfigure(encoding="utf-8")
    f.reconfigure(encoding="latin-1")
    print(repr(f.read()), f.tell())
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "'a\u{fffd}b\\n'\nrefused\nrefused\nb'a\\xff' 2\n100 100 '' 100\n1 1 'bc' 3\n0 0 'abc' 3\n\
         UnicodeDecodeError\nUnicodeDecodeError\n'z' 4\nUnicodeDecodeError\n\
         2 'b' 3 2 'b'\n'\u{a9}z' 4\n"
    );
}

#[test]
fn a_module_put_in_sys_modules_finds_namespace_packages_on_its_path() {
    let root = directory("namespace_packages");
    // As Chromium's tools/metrics setup_modules_lib.py does: a module made
    // by hand, whose `__path__` is the source root, whose folders have no
    // `__init__.py`.
    std::fs::create_dir_all(root.join("src/tools/metrics/histograms")).unwrap();
    std::fs::create_dir_all(root.join("src/other/pkg")).unwrap();
    std::fs::write(
        root.join("src/tools/metrics/histograms/extract.py"),
        "VALUE = \"extracted\"\n",
    )
    .unwrap();
    std::fs::write(root.join("src/other/pkg/__init__.py"), "INIT = True\n").unwrap();
    std::fs::write(root.join("src/other/mod.py"), "X = 1\n").unwrap();
    std::fs::write(
        root.join("main.py"),
        r##"import os, sys, types
here = os.path.dirname(os.path.abspath(__file__))
root = os.path.join(here, "src")
module = types.ModuleType("chromium_src")
module.__path__ = [root]
sys.modules["chromium_src"] = module
import chromium_src.tools.metrics.histograms.extract as extract
print(extract.VALUE)
import chromium_src.tools as tools
print(tools.__name__, [os.path.relpath(p, here) for p in tools.__path__], tools.__file__)
from chromium_src.other import pkg, mod
print(pkg.INIT, mod.X)
sys.path.insert(0, root)
import tools.metrics as m
print(m.__name__, [os.path.relpath(p, here) for p in m.__path__])
try:
    import chromium_src.missing
except ImportError as e:
    print(type(e).__name__)
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "extracted\nchromium_src.tools ['src/tools'] None\nTrue 1\n\
         tools.metrics ['src/tools/metrics']\nModuleNotFoundError\n"
    );
}

/// Namespace packages under a module the program made are found in zip
/// archives where their folder has an entry, and found again when that
/// module's `__path__` changes, as CPython finds them.
#[test]
fn namespace_packages_follow_zips_and_a_changing_path() {
    let root = directory("namespace_dynamic");
    std::fs::create_dir_all(root.join("a/pkg")).unwrap();
    std::fs::create_dir_all(root.join("b/pkg")).unwrap();
    std::fs::write(root.join("b/pkg/child.py"), "B = \"b\"\n").unwrap();
    std::fs::write(
        root.join("main.py"),
        r##"import os, sys, types, zipfile
here = os.path.dirname(os.path.abspath(__file__))
os.chdir(here)
with zipfile.ZipFile("exp.zip", "w") as z:
    z.writestr("zpkg/", "")
    z.writestr("zpkg/child.py", "Z = 'zip'\n")
with zipfile.ZipFile("imp.zip", "w") as z:
    z.writestr("ipkg/child.py", "Z = 'implicit'\n")
root = types.ModuleType("root")
root.__path__ = [os.path.join(here, "a"), "exp.zip", "imp.zip"]
sys.modules["root"] = root
import root.zpkg.child as zc
print(zc.Z, list(sys.modules["root.zpkg"].__path__))
try:
    import root.ipkg.child
except ImportError as e:
    print(type(e).__name__)
import root.pkg
root.__path__.append(os.path.join(here, "b"))
import root.pkg.child as child
print(child.B, [os.path.relpath(p, here) for p in root.pkg.__path__])
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "zip ['exp.zip/zpkg']\nModuleNotFoundError\nb ['a/pkg', 'b/pkg']\n"
    );
}

/// A namespace package's folders are found again only while its name is
/// still only folders and its `__path__` is the one it was given.
#[test]
fn namespace_packages_keep_their_path_as_cpythons_do() {
    let root = directory("namespace_kept");
    for folder in ["a/pkg", "b/pkg", "c/q", "d/q", "alt"] {
        std::fs::create_dir_all(root.join(folder)).unwrap();
    }
    std::fs::write(root.join("b/pkg/__init__.py"), "").unwrap();
    std::fs::write(root.join("b/pkg/extra.py"), "E = 1\n").unwrap();
    std::fs::write(root.join("alt/child.py"), "C = \"alt\"\n").unwrap();
    std::fs::write(root.join("d/q/dchild.py"), "D = \"d\"\n").unwrap();
    std::fs::write(
        root.join("main.py"),
        r##"import os, sys, types
here = os.path.dirname(os.path.abspath(__file__))
root = types.ModuleType("root")
root.__path__ = [os.path.join(here, "a"), os.path.join(here, "c")]
sys.modules["root"] = root
import root.pkg, root.q
root.__path__.append(os.path.join(here, "b"))
try:
    import root.pkg.extra
except ImportError as e:
    print(type(e).__name__)
print([os.path.relpath(p, here) for p in root.pkg.__path__])
root.q.__path__ = [os.path.join(here, "alt")]
root.__path__.append(os.path.join(here, "d"))
import root.q.child as child
print(child.C, [os.path.relpath(p, here) for p in root.q.__path__])
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(run.stdout, "ModuleNotFoundError\n['a/pkg']\nalt ['alt']\n");
}

/// A namespace package's own `__path__`, put back after another stood in
/// its place, has its folders found again for what changed meanwhile.
#[test]
fn a_namespace_path_put_back_sees_its_parents_changes() {
    let root = directory("namespace_put_back");
    for folder in ["g/pkg", "h/pkg", "alt2"] {
        std::fs::create_dir_all(root.join(folder)).unwrap();
    }
    std::fs::write(root.join("h/pkg/new.py"), "N = 'new'\n").unwrap();
    std::fs::write(root.join("alt2/child.py"), "C = 'alt2'\n").unwrap();
    std::fs::write(
        root.join("main.py"),
        r##"import os, sys, types
here = os.path.dirname(os.path.abspath(__file__))
root = types.ModuleType("root")
root.__path__ = [os.path.join(here, "g")]
sys.modules["root"] = root
import root.pkg
old = root.pkg.__path__
root.pkg.__path__ = [os.path.join(here, "alt2")]
root.__path__.append(os.path.join(here, "h"))
import root.pkg.child
root.pkg.__path__ = old
import root.pkg.new as n
print(root.pkg.child.C, n.N, [os.path.relpath(p, here) for p in root.pkg.__path__])
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(run.stdout, "alt2 new ['g/pkg', 'h/pkg']\n");
}

#[test]
fn struct_iter_unpack_and_prefixed_hex_read_as_in_cpython() {
    let root = directory("iter-unpack");
    std::fs::write(
        root.join("main.py"),
        r##"import struct

data = bytes(range(1, 20))
padded = data + b'\0' * (-len(data) % 8) if data else b'\0' * 8
for order in '<>':
    print('\n'.join(f'    0x{word:016x}ULL,' for (word,) in struct.iter_unpack(order + 'Q', padded)))
it = struct.iter_unpack('<hB', b'\x01\x00\x02\xff\xff\x03')
print(next(it), list(it))
print(list(struct.iter_unpack('>I', b'')))
for fmt, buf in (('<Q', b'123'), ('', b'')):
    try:
        struct.iter_unpack(fmt, buf)
    except struct.error as e:
        print('error', e)
print(f'{2**64 - 1:016x} {255:#06x} {0xdeadbeef:X}')
with open('out.h', 'w', newline='\n') as f:
    f.write('a\nb\n')
print(open('out.h', 'rb').read())
print(f'{-255:#08x}|{255:>#8x}|{255:<#8b}|{-5:+#06o}|{255:#x}')
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r##"    0x0807060504030201ULL,
    0x100f0e0d0c0b0a09ULL,
    0x0000000000131211ULL,
    0x0102030405060708ULL,
    0x090a0b0c0d0e0f10ULL,
    0x1112130000000000ULL,
(1, 2) [(-1, 3)]
[]
error iterative unpacking requires a buffer of a multiple of 8 bytes
error cannot iteratively unpack with a struct of length 0
ffffffffffffffff 0x00ff DEADBEEF
b'a\nb\n'
-0x000ff|    0xff|0b11111111|-0o005|0xff
"##
    );
}

/// `struct.iter_unpack` reads each record when it is asked for, so a big
/// buffer is not unpacked whole before the first.
#[test]
fn struct_iter_unpack_reads_a_record_at_a_time() {
    let root = directory("iter_unpack_lazy");
    std::fs::write(
        root.join("main.py"),
        r##"import struct
it = struct.iter_unpack("<H", b"\x01\x00\x02\x00\x03\x00")
print(iter(it) is it, next(it), it.__next__())
print([r for r in it], next(it, "done"))
big = struct.iter_unpack("B", bytes(8000000))
print(next(big), next(big))
for r in struct.iter_unpack(">bb", b"\x01\xff\x02\xfe"):
    print(r)
try:
    next(struct.iter_unpack("B", b""))
except StopIteration:
    print("stop")
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "True (1,) (2,)\n[(3,)] done\n(0,) (0,)\n(1, -1)\n(2, -2)\nstop\n"
    );
}

#[test]
fn builtin_types_take_parameters_and_typed_dicts_make_dicts() {
    let root = directory("generic_alias");
    // As Chromium's tools/metrics extract_histograms.py declares them.
    std::fs::write(
        root.join("main.py"),
        r##"import logging
from typing import Optional, TypedDict


class ExtractionErrors(list[str]):
    """A list of error strings."""

    def AppendAndLog(self, error: str) -> None:
        self.append(error)


errors = ExtractionErrors()
errors.AppendAndLog("bad")
errors.append("worse")
print(errors, len(errors), isinstance(errors, list), bool(errors))
print(errors[0], list(errors), errors + ["x"])


class Counts(dict[str, int]):
    def bump(self, k):
        self[k] = self.get(k, 0) + 1


c = Counts()
c.bump("a")
c.bump("a")
print(c, isinstance(c, dict))


class VariantDict(TypedDict, total=False):
    name: str
    summary: Optional[str]


v = VariantDict(name="n")
print(v, type(v) is dict)
print(sorted(VariantDict.__optional_keys__), VariantDict.__total__)
x: list[tuple[str, int]] = []
print(x)
from typing import Required, NotRequired
class D(TypedDict):
    name: NotRequired[str]
    size: int
class E(TypedDict, total=False):
    name: Required[str]
    size: int
class F(E):
    size: Required[int]
for k in (D, E, F):
    print(k.__name__, sorted(k.__required_keys__), sorted(k.__optional_keys__))
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r##"['bad', 'worse'] 2 True True
bad ['bad', 'worse'] ['bad', 'worse', 'x']
{'a': 2} True
{'name': 'n'} True
['name', 'summary'] False
[]
D ['size'] ['name']
E ['name'] ['size']
F ['name', 'size'] []
"##
    );
}

#[test]
fn dataclasses_read_typing_hints_with_their_origins() {
    let root = directory("typing-alias");
    std::fs::write(
        root.join("main.py"),
        r##"import dataclasses
import typing
from dataclasses import dataclass, field
from enum import Enum, Flag, auto
from typing import ClassVar, Dict, List, Optional, Union


class ColumnFlag(Flag):
    NONE = 0
    SORTED = auto()
    SET_ID = auto()


class Access(Enum):
    DEFAULT = auto()
    HIGH = auto()


@dataclass(frozen=True)
class Column:
    name: str
    flags: ColumnFlag = ColumnFlag.NONE
    access: Access = Access.DEFAULT
    joinable: Optional[str] = None
    tags: List[str] = field(default_factory=list)
    count: ClassVar[int] = 0


c = Column("ts", flags=ColumnFlag.SORTED | ColumnFlag.SET_ID)
print(c.name, c.flags, c.access, c.joinable, c.tags, Column.count)
print([f.name for f in dataclasses.fields(Column)])
print(ColumnFlag.SORTED in c.flags, ColumnFlag.NONE.__class__.__hash__ is None)
try:
    @dataclass
    class Bad:
        items: list = []
except ValueError:
    print("mutable default refused")
for hint in (Optional[int], List[str], Dict[str, List[int]], ClassVar[int], Union[int, str]):
    print(typing.get_origin(hint) in (Union, list, dict, ClassVar), len(typing.get_args(hint)), typing.get_args(hint)[0] in (int, str))
print(type(ClassVar[int]) is typing._GenericAlias, ClassVar[int].__origin__ is ClassVar)
print(List[int] == List[int], List[int] == List[str])
for v in (None, True, "", (), [], {}, set()):
    print(type(v).__name__, v.__class__.__hash__ is None)
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r##"ts ColumnFlag.SORTED|SET_ID Access.DEFAULT None [] 0
['name', 'flags', 'access', 'joinable', 'tags']
True False
mutable default refused
True 2 True
True 1 True
True 2 True
True 1 True
True 2 True
True True
True False
NoneType False
bool False
str False
tuple False
list True
dict True
set True
"##
    );
}

/// Parameterized hints hash as they compare, collection hints stand for
/// collections.abc's classes, and Annotated stands for what it annotates,
/// as CPython's do.
#[test]
fn typing_hints_hash_compare_and_derive_as_cpythons_do() {
    let root = directory("typing_hints");
    std::fs::write(
        root.join("main.py"),
        r##"import collections.abc
from typing import Optional, Union, Callable, Mapping, Annotated, get_origin, get_args, Sequence
print(len({Optional[int]: 1, Union[int, type(None)]: 2}), Optional[int] == Union[int, type(None)])
print(hash(Callable[[int], str]) == hash(Callable[[int], str]), get_origin(Callable[[int], str]) is collections.abc.Callable)
print(get_origin(Mapping[str, int]) is collections.abc.Mapping, get_origin(Sequence[int]) is collections.abc.Sequence)
class X(Mapping[str, int]):
    def __getitem__(self, k): return 1
    def __iter__(self): return iter(["a"])
    def __len__(self): return 1
print(issubclass(X, collections.abc.Mapping), dict(X()))
a = Annotated[int, "units"]
print(a.__origin__ is int, a.__metadata__, get_origin(a) is Annotated, get_args(a) == (int, "units"))
print(a == Annotated[int, "units"], a == Annotated[int, "other"], hash(a) == hash(Annotated[int, "units"]))
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "1 True\nTrue True\nTrue True\nTrue {'a': 1}\n\
         True ('units',) True True\nTrue False True\n"
    );
}

/// A base that is not a class stands for what its `__mro_entries__` gives
/// for all the bases written: none, one or several classes (PEP 560); and
/// an annotated type annotated again is one.
#[test]
fn bases_go_through_mro_entries_as_in_cpython() {
    let root = directory("mro_entries");
    std::fs::write(
        root.join("main.py"),
        r##"from typing import Annotated, get_args, get_origin
n = Annotated[Annotated[int, "x"], "y"]
print(get_args(n) == (int, "x", "y"), get_origin(n) is Annotated, n.__metadata__)
class A: pass
class B: pass
class Other: pass
class Proxy:
    def __mro_entries__(self, bases):
        print("seen", len(bases), bases[1] is Other)
        return (A, B)
class Child(Proxy(), Other): pass
print([k.__name__ for k in Child.__mro__ if k is not object])
class Gone:
    def __mro_entries__(self, bases):
        return ()
class Alone(Gone(), A): pass
print([k.__name__ for k in Alone.__mro__ if k is not object])
class Broken:
    def __getattribute__(self, name):
        raise RuntimeError("broken base")
try:
    class C(Broken()): pass
except RuntimeError as e:
    print("RuntimeError", e)
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "True True ('x', 'y')\nseen 2 True\n['Child', 'A', 'B', 'Other']\n\
         ['Alone', 'A']\nRuntimeError broken base\n"
    );
}

/// TypedDict qualifiers are read through aliases and Annotated, its
/// classes refuse instance checks, Annotated wraps any class, and
/// `__mro_entries__` must give a tuple, as in CPython.
#[test]
fn typed_dict_qualifiers_and_checks_as_in_cpython() {
    let root = directory("typed_dict_checks");
    std::fs::write(
        root.join("main.py"),
        r##"from typing import TypedDict, NotRequired as NR, Required, Annotated, get_args
class D(TypedDict):
    name: NR[str]
    tag: Annotated[NR[str], "label"]
    size: int
class E(TypedDict, total=False):
    name: Annotated[Required[str], "x"]
    size: int
print(sorted(D.__required_keys__), sorted(D.__optional_keys__))
print(sorted(E.__required_keys__), sorted(E.__optional_keys__))
try:
    isinstance(D(name="n"), D)
except TypeError as e:
    print("TypeError", e)
class C:
    __metadata__ = ("internal",)
a = Annotated[C, "units"]
print(a.__origin__ is C, a.__metadata__)
class Proxy:
    def __mro_entries__(self, bases):
        return []
try:
    class Child(Proxy()): pass
except TypeError as e:
    print("TypeError", e)
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "['size'] ['name', 'tag']\n['name'] ['size']\n\
         TypeError TypedDict does not support instance and class checks\n\
         True ('units',)\nTypeError __mro_entries__ must return a tuple\n"
    );
}

#[test]
fn the_recursion_limit_reads_back_as_set() {
    let root = directory("recursion-limit");
    std::fs::write(
        root.join("main.py"),
        r##"import sys

print(sys.getrecursionlimit())
sys.setrecursionlimit(max(sys.getrecursionlimit(), 20000))
print(sys.getrecursionlimit())
for bad in (0, -3, 1.5, "9"):
    try:
        sys.setrecursionlimit(bad)
    except (ValueError, TypeError) as e:
        print(type(e).__name__, e)
print(sys.getrecursionlimit())
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r##"1000
20000
ValueError recursion limit must be greater or equal than 1
ValueError recursion limit must be greater or equal than 1
TypeError 'float' object cannot be interpreted as an integer
TypeError 'str' object cannot be interpreted as an integer
20000
"##
    );
}

#[test]
fn the_recursion_limit_takes_what_cpython_takes() {
    let root = directory("recursion-limit-arguments");
    std::fs::write(
        root.join("main.py"),
        r##"import sys


class Limit(int):
    pass


class Index:
    def __index__(self):
        return 3000


class Bad:
    def __index__(self):
        return "no"


class Plain:
    pass


class Static:
    __index__ = staticmethod(lambda: 1200)


class FromClass:
    @classmethod
    def __index__(cls):
        return 1300 if cls is FromClass else 0


class Typed:
    @property
    def __index__(self):
        return lambda: 1400


for kind in (Static, FromClass, Typed):
    sys.setrecursionlimit(kind())
    print(sys.getrecursionlimit())
plain = Plain()
setattr(plain, "$value", 2500)
shadowed = Index()
shadowed.__index__ = lambda: 2500
sys.setrecursionlimit(shadowed)
print(sys.getrecursionlimit())
sys.setrecursionlimit(Limit(1500))
print(sys.getrecursionlimit())
sys.setrecursionlimit(Index())
print(sys.getrecursionlimit())
sys.setrecursionlimit(2**31 - 1)
print(sys.getrecursionlimit() == 2**31 - 1)
sys.setrecursionlimit(4000)
for call in (
    lambda: sys.setrecursionlimit(2**31),
    lambda: sys.setrecursionlimit(sys.maxsize),
    lambda: sys.setrecursionlimit(Bad()),
    lambda: sys.setrecursionlimit(),
    lambda: sys.setrecursionlimit(2000, 3000),
    lambda: sys.setrecursionlimit(limit=5),
    lambda: sys.getrecursionlimit(1),
    lambda: sys.setrecursionlimit(plain),
):
    try:
        call()
    except (OverflowError, TypeError) as e:
        print(type(e).__name__, e)
print(sys.getrecursionlimit())
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r##"1200
1300
1400
3000
1500
3000
True
OverflowError Python int too large to convert to C int
OverflowError Python int too large to convert to C int
TypeError __index__ returned non-int (type str)
TypeError sys.setrecursionlimit() takes exactly one argument (0 given)
TypeError sys.setrecursionlimit() takes exactly one argument (2 given)
TypeError sys.setrecursionlimit() takes no keyword arguments
TypeError sys.getrecursionlimit() takes no arguments (1 given)
TypeError 'Plain' object cannot be interpreted as an integer
4000
"##
    );
}

#[test]
fn datetimes_format_by_strftime_in_f_strings() {
    let root = directory("datetime-format");
    std::fs::write(
        root.join("main.py"),
        r##"import datetime

date = datetime.datetime.fromtimestamp(1793509200, tz=datetime.timezone.utc)
print(f'  // {date:%b %d %Y %H:%M:%S}')
print(f'{date}', format(date, ''), '{:%Y-%m-%d}'.format(date))
d = datetime.date(2026, 11, 12)
print(f'{d:%A %d %B %Y}', f'{d}', format(d, '%j'))
try:
    d.__format__(3)
except TypeError as e:
    print('TypeError', e)
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, r##""##);
    assert_eq!(
        run.stdout,
        r##"  // Nov 01 2026 05:00:00
2026-11-01 05:00:00+00:00 2026-11-01 05:00:00+00:00 2026-11-01
Thursday 12 November 2026 2026-11-12 316
TypeError __format__() argument 1 must be str, not int
"##
    );
}

#[test]
fn datetimes_format_their_zone_and_locale_forms() {
    let root = directory("datetime-zone-format");
    std::fs::write(
        root.join("main.py"),
        r##"from datetime import date, datetime, timedelta, timezone

ist = timezone(timedelta(hours=5, minutes=30), 'IST')
dt = datetime(2026, 11, 12, 7, 5, 9, tzinfo=ist)
print(format(dt, '%Y-%m-%d %z %Z'))
print(f"{dt:%z|%Z}")
west = timezone(-timedelta(hours=3, seconds=15))
print(f"{datetime(2026, 1, 2, tzinfo=west):%z %Z}")
print(f"{datetime(2026, 1, 2, tzinfo=timezone.utc):%z %Z}")
naive = datetime(2026, 1, 2, 3, 4, 5)
print(repr(f"{naive:%z|%Z}"))
print(f"{naive:%c|%x|%X}")
print(f"{date(2026, 11, 12):%c|%x|%X}")
print(f"{date(2026, 11, 12):%Y-%m-%d}", f"{date(2026, 11, 12)}")
print(datetime(2026, 1, 2, tzinfo=west).isoformat())
print(datetime(2026, 1, 2, tzinfo=ist).isoformat())


from datetime import tzinfo


class Local(tzinfo):
    def utcoffset(self, dt):
        raise RuntimeError("no offset")

    def tzname(self, dt):
        return "Local"

    def dst(self, dt):
        return None


odd = datetime(2026, 11, 12, tzinfo=Local())
print(odd.strftime('%Y'), odd.strftime('%Z'), f"{odd:%Y %Z}")
try:
    odd.strftime('%z')
except RuntimeError as e:
    print('RuntimeError', e)
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r##"2026-11-12 +0530 IST
+0530|IST
-030015 UTC-03:00:15
+0000 UTC
'|'
Fri Jan  2 03:04:05 2026|01/02/26|03:04:05
Thu Nov 12 00:00:00 2026|11/12/26|00:00:00
2026-11-12 2026-11-12
2026-01-02T00:00:00-03:00:15
2026-01-02T00:00:00+05:30
2026 Local 2026 Local
RuntimeError no offset
"##
    );
}

#[test]
fn stat_and_utime_keep_nanoseconds_exactly() {
    let root = directory("stat-ns");
    std::fs::write(
        root.join("main.py"),
        r##"import os

with open('a.d.ts', 'w') as f:
    f.write('export {};\n')
os.utime('a.d.ts', ns=(1700000000123456789, 1700000001987654321))
st = os.stat('a.d.ts')
print(st.st_atime_ns, st.st_mtime_ns, st.st_ctime_ns > 0)
print(st.st_mtime == st.st_mtime_ns / 1e9, int(st.st_mtime), st[8])
before = (st.st_atime_ns, st.st_mtime_ns)
# run_with_restat: the tool rewrites the file with the same contents...
with open('a.d.ts', 'w') as f:
    f.write('export {};\n')
print(os.stat('a.d.ts').st_mtime_ns != before[1])
# ...and its times are put back exactly.
os.utime('a.d.ts', ns=before)
st = os.stat('a.d.ts')
print((st.st_atime_ns, st.st_mtime_ns) == before)
os.utime('a.d.ts', (1600000000.5, 1600000001.25))
print(os.stat('a.d.ts').st_mtime_ns)
try:
    os.utime('a.d.ts', ns=(1.5, 2))
except TypeError as e:
    print('TypeError', e)
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, r##""##);
    assert_eq!(
        run.stdout,
        r##"1700000000123456789 1700000001987654321 True
False 1700000001 1700000001
True
True
1600000001250000000
TypeError 'float' object cannot be interpreted as an integer
"##
    );
}

#[test]
fn utime_takes_exact_nanoseconds_as_cpython_takes_them() {
    let root = directory("utime-nanoseconds");
    std::fs::write(
        root.join("main.py"),
        r##"import os


class I(int):
    pass


class X:
    def __index__(self):
        return 5


open('f', 'w').close()
os.utime('f', ns=(I(1_000_000_000), I(2_000_000_123)))
s = os.stat('f')
print(s.st_atime_ns, s.st_mtime_ns)
os.utime('f', ns=(-1_000_000_000, -1_500_000_000))
s = os.stat('f')
print(s.st_mtime, s.st_mtime_ns, s.st_atime, s.st_atime_ns)
far = 20_000_000_000 * 1_000_000_000 + 7
os.utime('f', ns=(far, far))
print('set')
for bad in (X(), 1.5, 'x', None):
    try:
        os.utime('f', ns=(bad, 1))
    except TypeError as e:
        print('TypeError', e)
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r##"1000000000 2000000123
-1.5 -1500000000 -1.0 -1000000000
set
TypeError unsupported operand type(s) for divmod(): 'X' and 'int'
TypeError 'float' object cannot be interpreted as an integer
TypeError unsupported operand type(s) for divmod(): 'str' and 'int'
TypeError unsupported operand type(s) for divmod(): 'NoneType' and 'int'
"##
    );
}

#[test]
fn argparse_file_types_open_what_they_name() {
    let root = directory("file-type");
    std::fs::write(root.join("in.gperf"), "a, 1\nb, 2\n").unwrap();
    std::fs::write(
        root.join("main.py"),
        r##"import argparse
import sys

parser = argparse.ArgumentParser()
parser.add_argument('--reverse', action='store_const', dest='reverse', const=True, default=False)
parser.add_argument('infile', nargs='?', type=argparse.FileType('r'), default=sys.stdin)
parser.add_argument('outfile', nargs='?', type=argparse.FileType('w'), default=sys.stdout)
args = parser.parse_args(['--reverse', 'in.gperf', 'out.cc'])
print(args.reverse, args.infile.read().splitlines())
args.outfile.write('done\n')
args.outfile.close()
print(open('out.cc').read(), end='')
args = parser.parse_args(['-', '-'])
print(args.infile is sys.stdin, args.outfile is sys.stdout)
t = argparse.FileType('r', encoding='utf-8')
print(t('in.gperf').readline(), end='')
try:
    parser.parse_args(['missing.gperf'])
except SystemExit as e:
    print('exit', e.code)
try:
    argparse.FileType('r+')('-')
except ValueError as e:
    print('ValueError', e)
for mode in ('r+', 'a', 'rb'):
    print(mode, argparse.FileType(mode)('-') in (sys.stdin, sys.stdout, sys.stdin.buffer))
try:
    argparse.FileType('t')('-')
except ValueError as e:
    print('ValueError', e)
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(
        run.stderr,
        r##"usage: main.py [-h] [--reverse] [infile] [outfile]
main.py: error: argument infile: can't open 'missing.gperf': [Errno 2] No such file or directory: 'missing.gperf'
"##
    );
    assert_eq!(
        run.stdout,
        r##"True ['a, 1', 'b, 2']
done
True True
a, 1
exit 2
r+ True
a True
rb True
ValueError argument "-" with mode 't'
"##
    );
}

#[test]
fn argparse_file_types_raise_what_cpython_raises() {
    // No `import sys`: standard streams are found without it.
    let root = directory("file-type-errors");
    std::fs::write(
        root.join("main.py"),
        r##"import argparse
import pathlib

print(argparse.FileType('r')('-').name)
print(argparse.FileType('wb')('-') is __import__('sys').stdout.buffer)
for call in (
    lambda: argparse.FileType('invalid')('file.txt'),
    lambda: argparse.FileType(mode=None)('input.txt'),
    lambda: argparse.FileType(mode=None)('-'),
    lambda: argparse.FileType('r', encoding='nope')('main.py'),
    lambda: argparse.FileType('r')('missing.txt'),
):
    try:
        call()
    except Exception as e:
        print(type(e).__name__, e)


class P:
    def __fspath__(self):
        return 'main.py'

    def __str__(self):
        return 'shown'


f = argparse.FileType('r')(P())
print(f.readline().strip())
f.close()
f = argparse.FileType('r')(pathlib.Path('main.py'))
print(f.name)
f.close()


class Mode(str):
    pass


print(argparse.FileType(Mode('r'))('-').name)
f = argparse.FileType(Mode('r'))('main.py')
print(f.readline().strip())
f.close()


class Writing(str):
    def __contains__(self, letter):
        return letter == 'w'


import sys
print(argparse.FileType(Writing('r'))('-') is sys.stdout)
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r##"<stdin>
True
ValueError invalid mode: 'invalid'
TypeError open() argument 'mode' must be str, not None
TypeError argument of type 'NoneType' is not iterable
LookupError unknown encoding: nope
ArgumentTypeError can't open 'missing.txt': [Errno 2] No such file or directory: 'missing.txt'
import argparse
main.py
<stdin>
import argparse
True
"##
    );
}

#[test]
fn files_opened_to_update_are_written_in_place() {
    let root = directory("read-write");
    std::fs::write(
        root.join("main.py"),
        r##"import os

with open('a.ts', 'w', encoding='utf-8') as f:
    f.write('import x from "./x";\nconst y = 1;\nexport {y};\n')

# protoc_wrapper.py's rewrite: read every line, change some, write back.
with open('a.ts', 'r+', encoding='utf-8') as f:
    print(f.writable(), f.readable())
    lines = f.readlines()
    lines = [l.replace('"./x"', '"./x.js"') for l in lines if not l.startswith('const')]
    f.seek(0)
    f.writelines(lines)
    print(f.truncate())
print(repr(open('a.ts').read()))

with open('b.bin', 'wb') as f:
    f.write(b'0123456789')
with open('b.bin', 'r+b') as f:
    print(f.read(3))
    f.write(b'XY')
    print(f.read(2), f.tell())
    f.seek(0)
    print(f.read())
    print(f.truncate(4), f.tell())
print(open('b.bin', 'rb').read(), os.path.getsize('b.bin'))

with open('c.txt', 'w') as f:
    f.write('héllo wörld\n')
with open('c.txt', 'r+', encoding='utf-8') as f:
    print(f.read(3))
    f.seek(f.tell())
    f.write('LL')
    print(repr(f.read()))
print(repr(open('c.txt', encoding='utf-8').read()))
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, r##""##);
    assert_eq!(
        run.stdout,
        r##"True True
36
'import x from "./x.js";\nexport {y};\n'
b'012'
b'56' 7
b'012XY56789'
4 10
b'012X' 4
hél
' wörld\n'
'hélLL wörld\n'
"##
    );
}

/// A list subclass that defines `__hash__` is hashable, and is a dict key
/// and set member by its hash and its (list) equality: SPIRV-Tools'
/// StringList, which ggt.py keys its tables by (Erica's run, 2026-11-14).
#[test]
fn a_list_subclass_with_a_hash_is_a_key() {
    let root = directory("hashed-list");
    std::fs::write(
        root.join("main.py"),
        r##"import functools
from typing import Dict, List

class StringList(list):
    def __init__(self, strs: List[str]) -> None:
        super().__init__(strs)

    def __hash__(self) -> int:
        return functools.reduce(lambda h, ir: hash((h, hash(ir))), self, 0)

entry: Dict[StringList, int] = {}
a = StringList(['x', 'y'])
entry[a] = 1
print(StringList(['x', 'y']) in entry, StringList(['y']) in entry)
print(entry[StringList(['x', 'y'])], len({a, StringList(['x', 'y'])}))
print(hash(a) == hash(StringList(['x', 'y'])), a == ['x', 'y'])
try:
    hash(['x'])
except TypeError as e:
    print(e)

class S(str):
    def __hash__(self):
        return 7

print(S('a') in 'abc', S('a') in {'a': 1}, S('a') in {S('a')}, S('z') in ['z'])

class D(dict):
    pass

class Q(set):
    pass

d, q = D(), Q()
d[a] = 1
q.add(a)
print(a in d, StringList(['x', 'y']) in d, a in q, StringList(['x', 'y']) in q)

class Never(str):
    def __hash__(self):
        return 1

    def __eq__(self, other):
        return False

n = Never('a')
print(n in [n], n in (n,), n in ['a'], 'b' in [S('b')])
print(S('a') in iter(['a']), S('z') in iter(['a']))
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "True False\n1 1\nTrue True\nunhashable type: 'list'\nTrue False True True\nTrue True True True\nTrue True False True\nTrue False\n"
    );
}

/// `a+` starts at the end and writes there wherever it has read, and `w+`
/// reads back what it wrote: json5_generator.py's write-if-changed, which
/// Blink's generators run (Erica's run, 2026-11-14).
#[test]
fn files_opened_to_append_or_write_are_read_too() {
    let root = directory("append-update");
    std::fs::write(
        root.join("main.py"),
        r##"with open('d.txt', 'w') as f:
    f.write('old\n')
for contents in ('old\n', 'new contents\n'):
    with open('d.txt', 'a+', newline='') as f:
        print(repr(f.read()), f.tell(), f.readable(), f.writable())
        f.seek(0)
        if f.read() != contents:
            f.truncate(0)
            f.write(contents)
print(repr(open('d.txt').read()))
with open('d.txt', 'a+') as f:
    f.write('more\n')
    f.seek(0)
    print(repr(f.readline()), repr(f.read()))
with open('e.txt', 'w+') as f:
    f.write('abc')
    f.seek(0)
    print(f.read(), f.tell())
    f.seek(1)
    f.write('X')
print(open('e.txt').read())

import os
# Two a+ handles each append to the file as it is (Devin on #253).
with open('h.txt', 'w') as f:
    f.write('abc')
first, second = open('h.txt', 'a+'), open('h.txt', 'a+')
first.write('X')
second.write('Y')
second.seek(0)
print(second.read(), second.tell())
first.close()
second.close()
print(open('h.txt').read())
# Bytes that do not decode do not stop an append.
with open('g.txt', 'wb') as f:
    f.write(b'\xff')
with open('g.txt', 'a+') as f:
    f.write('ok')
print(open('g.txt', 'rb').read())
# A file of only a byte-order mark: its end is after the mark.
with open('m.txt', 'wb') as f:
    f.write(b'\xff\xfe')
with open('m.txt', 'a+', encoding='utf-16') as f:
    print(f.tell(), f.truncate(), os.path.getsize('m.txt'))
    f.write('A')
print(repr(open('m.txt', encoding='utf-16').read()), os.path.getsize('m.txt'))
# A file an x+ open made is not written through a link put in its place.
with open('t.txt', 'w') as f:
    pass
made = open('x.txt', 'x+')
made.write('a')
os.remove('x.txt')
os.symlink('t.txt', 'x.txt')
try:
    made.seek(0)
    made.write('b')
except OSError:
    pass
made.close()
print(repr(open('t.txt').read()))
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r##"'' 4 True True
'' 4 True True
'new contents\n'
'new contents\n' 'more\n'
abc 3
aXc
abcXY 5
abcXY
b'\xffok'
2 2 2
'A' 4
''
"##
    );
}

#[test]
fn files_updated_in_place_hold_what_each_write_and_cut_left() {
    let root = directory("update-in-place");
    std::fs::write(
        root.join("main.py"),
        r##"def fresh(name, data):
    with open(name, 'wb') as f:
        f.write(data)


fresh('a.txt', b'abc')
with open('a.txt', 'r+') as f:
    f.write('X')
    f.write('Y')
print(open('a.txt', 'rb').read())

fresh('b.txt', b'abcdef')
with open('b.txt', 'r+') as f:
    f.write('XY')
    print(f.truncate())
    f.write('Z')
print(open('b.txt', 'rb').read())

fresh('c.txt', b'abcdef')
with open('c.txt', 'r+') as f:
    print(f.truncate(4))
    f.write('Q')
    print(repr(f.read()))
print(open('c.txt', 'rb').read())

fresh('d.txt', b'ab')
with open('d.txt', 'r+', encoding='ascii', errors='replace') as f:
    f.write('\xe9')
    f.seek(0)
    print(repr(f.read()))
print(open('d.txt', 'rb').read())

fresh('e.txt', 'a\xe9z'.encode())
with open('e.txt', 'r+', encoding='utf-8') as f:
    print(f.truncate(2))
print(open('e.txt', 'rb').read())

fresh('g.bin', b'0123456789')
with open('g.bin', 'r+b') as f:
    print(f.read(3))
    f.write(b'xy')
    print(f.read(2), f.tell())
    print(f.truncate(), f.tell())
print(open('g.bin', 'rb').read())

fresh('h.txt', b'a\\U0001f600z')
with open('h.txt', 'r+', encoding='unicode_escape') as f:
    print(f.truncate(5))
print(open('h.txt', 'rb').read())
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r##"b'XYc'
2
b'XYZ'
4
'bcd'
b'Qbcd'
'?b'
b'?b'
2
b'a\xc3'
b'012'
b'56' 7
7 7
b'012xy56'
5
b'a\\U00'
"##
    );
}

#[test]
fn named_tuple_types_serve_as_bases() {
    let root = directory("namedtuple-base");
    std::fs::write(
        root.join("main.py"),
        r##"from collections import namedtuple

FIELDS = ["modrm", "modreg", "imm_control", "vsib"]


class InstrFlags(namedtuple("InstrFlags", FIELDS)):
    def __new__(cls, **kwargs):
        init = {**{f: 0 for f in cls._fields}, **kwargs}
        return super(InstrFlags, cls).__new__(cls, **init)

    def _encode(self):
        return sum(v << (i * 4) for i, v in enumerate(self))


f = InstrFlags(modrm=1, vsib=2)
print(f, f.modrm, f.vsib, f[3], len(f), isinstance(f, tuple), isinstance(f, InstrFlags))
print(f._encode(), f._fields, f._asdict())
g = f._replace(modreg=3)
print(g, type(g).__name__, g._encode(), f == (1, 0, 0, 2), hash(f) == hash((1, 0, 0, 2)))
print(InstrFlags._make([4, 3, 2, 1]))
Point = namedtuple("Point", "x y", defaults=[0])


class P3(Point):
    def norm(self):
        return abs(self.x) + abs(self.y)


p = P3(3, -4)
print(p, p.norm(), P3(1), P3(y=2, x=1), sorted([P3(2, 1), P3(1, 5)]))
try:
    g._replace(nope=1)
except TypeError as e:
    print("TypeError", e)
try:
    P3(1, 2, 3)
except TypeError as e:
    print("TypeError", e)
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, r##""##);
    assert_eq!(
        run.stdout,
        r##"InstrFlags(modrm=1, modreg=0, imm_control=0, vsib=2) 1 2 2 4 True True
8193 ('modrm', 'modreg', 'imm_control', 'vsib') {'modrm': 1, 'modreg': 0, 'imm_control': 0, 'vsib': 2}
InstrFlags(modrm=1, modreg=3, imm_control=0, vsib=2) InstrFlags 8241 True True
InstrFlags(modrm=4, modreg=3, imm_control=2, vsib=1)
P3(x=3, y=-4) 7 P3(x=1, y=0) P3(x=1, y=2) [P3(x=1, y=5), P3(x=2, y=1)]
TypeError Got unexpected field names: ['nope']
TypeError Point.__new__() takes from 2 to 3 positional arguments but 4 were given
"##
    );
}

#[test]
fn enum_classes_keep_properties_and_methods_apart() {
    let root = directory("enum-members");
    std::fs::write(
        root.join("main.py"),
        r##"from enum import Enum


class K(Enum):
    A = 1
    B = 2

    @property
    def is_a(self):
        return self != K.B and self == K.A

    @staticmethod
    def make():
        return K.A

    @classmethod
    def names(cls):
        return [k.name for k in cls]


print(list(K), K.A.is_a, K.B.is_a, K.make(), K.names())
p = property(lambda s: 1)
print(isinstance(p, property), type(p).__name__, type(p) is property)
print(isinstance(staticmethod(len), staticmethod), isinstance(classmethod(len), classmethod))
print(isinstance(len, property), isinstance(p, staticmethod))
name = "VPADDB"
print(name + "_128"[name[-1] not in "0123456789":], "abc"[True:], "abc"[:False], [1, 2, 3][False:True])
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, r##""##);
    assert_eq!(
        run.stdout,
        r##"[<K.A: 1>, <K.B: 2>] True False K.A ['A', 'B']
True property True
True True
False False
VPADDB128 bc  [1]
"##
    );
}

#[test]
fn classes_deriving_from_a_named_tuple_type_count_as_its() {
    let root = directory("namedtuple-base-identity");
    std::fs::write(
        root.join("main.py"),
        r##"from collections import namedtuple

Point = namedtuple('Point', 'x y', defaults=[0])


class P(Point):
    pass


class Q(Point):
    def total(self):
        return self.x + self.y


print(isinstance(P(1, 2), Point), issubclass(P, Point), issubclass(Q, Point))
print(isinstance(Point(1, 2), P), issubclass(P, Q))
print(P.__mro__[1] is Q.__mro__[1])
Point._field_defaults['y'] = 5


class R(Point):
    pass


print(Point(1).y, R(1).y, Q(1, 4).total())
p = property(lambda self: 1)
print(type(p) is property, p.__class__ is property)
s = staticmethod(len)
c = classmethod(len)
print(isinstance(s, staticmethod), isinstance(c, classmethod), isinstance(s, classmethod))
odd = namedtuple('staticmethod', 'x')
print(isinstance(odd, staticmethod), isinstance(namedtuple('classmethod', 'x'), classmethod))
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r##"True True True
False False
True
0 0 5
True True
True True False
False False
"##
    );
}

#[test]
fn marshal_keeps_code_and_leaves_files_past_what_it_read() {
    let root = directory("marshal-code");
    std::fs::write(
        root.join("main.py"),
        r##"import marshal

code = compile("x = 6 * 7\nprint('ran', x)\n", "<template>", "exec")
data = marshal.dumps(code)
again = marshal.loads(data)
exec(again)
ns = {}
exec(marshal.loads(marshal.dumps(compile("y = [1, 2] * 2", "t.py", "exec"))), ns)
print(ns["y"])
print(eval(marshal.loads(marshal.dumps(compile("3 + 4", "<e>", "eval")))))
print(marshal.loads(marshal.dumps((1, "a", {"k": [None, True]}))))
with open("c.bin", "wb") as f:
    marshal.dump(code, f)
with open("c.bin", "rb") as f:
    exec(marshal.load(f))
try:
    marshal.dumps(object())
except ValueError as e:
    print("ValueError", e)
import io
import pickle

# Jinja's bytecode cache: a magic, a pickled checksum, then the code.
out = io.BytesIO()
out.write(b"j2")
pickle.dump("sum", out, 2)
marshal.dump(code, out)
f = io.BytesIO(out.getvalue())
print(f.read(2), pickle.load(f), code.co_filename)
exec(marshal.load(f))
print(f.read())
for bad in (b"", b"("):
    try:
        marshal.loads(bad)
    except EOFError as e:
        print("EOFError", e)
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, r##""##);
    assert_eq!(
        run.stdout,
        r##"ran 42
[1, 2, 1, 2]
7
(1, 'a', {'k': [None, True]})
ran 42
ValueError unmarshallable object
b'j2' sum <template>
ran 42
b''
EOFError EOF read where object expected
EOFError marshal data too short
"##
    );
}

#[test]
fn marshal_and_pickle_leave_what_follows_a_value() {
    // Data this test writes itself, read back.
    let root = directory("marshal-trailing");
    std::fs::write(
        root.join("main.py"),
        r##"import io
import marshal
import pickle

f = io.BytesIO(marshal.dumps(7) + b'\xff')
print(marshal.load(f), f.read())
print(marshal.loads(marshal.dumps((1, 'a')) + b'\xfe\xff'))


class Stream(io.RawIOBase):
    def __init__(self, data):
        self.data = data

    def readable(self):
        return True

    def readinto(self, buffer):
        n = min(len(buffer), len(self.data))
        buffer[:n] = self.data[:n]
        self.data = self.data[n:]
        return n


print(pickle.load(Stream(pickle.dumps(1) + b'next')))
print(marshal.load(Stream(marshal.dumps(5) + b'next')))
f = io.BytesIO(pickle.dumps([1, 2]) + b'rest')
print(pickle.load(f), f.read())
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r##"7 b'\xff'
(1, 'a')
1
5
[1, 2] b'rest'
"##
    );
}

#[test]
fn frozensets_are_keys_by_their_elements() {
    let root = directory("frozenset-keys");
    std::fs::write(
        root.join("main.py"),
        r##"d = {frozenset(('',)): None}
k = frozenset({''})
print(k in d, hash(k) == hash(frozenset(('',))), k == frozenset(('',)))
print(frozenset([1, 2]) in {frozenset([2, 1]): 1})
print({frozenset('ab'): 1}.get(frozenset('ba')))
s = {frozenset([1]), frozenset([1])}
print(len(s))
print(frozenset() in {frozenset(): 0})
print(hash(frozenset([1, 2])) == hash(frozenset([2, 1])))
words = set()
words.add('')
print(frozenset(words) in d)
print(frozenset(x for x in ['']) in d)
import sys
print(sys.warnoptions)
source = {'a': 1}
view = source.keys()
try:
    {view: 7}
except TypeError as e:
    print(type(e).__name__)
class H:
    def __init__(self, n):
        self.n = n
    def __hash__(self):
        return 7
    def __eq__(self, other):
        return self.n == other.n
left = frozenset([H(1)])
right = frozenset([H(1)])
lookup = {right: 1}
print(right in lookup, left == right, right in lookup)
try:
    view in {}
except TypeError as e:
    print(type(e).__name__)
class A:
    def __hash__(self):
        return hash('a')
    def __eq__(self, other):
        return other == 'a' or isinstance(other, A)
held = frozenset([A()])
table = {held: 1}
print(held in table, table[held])
print(sys in sys.__dict__, sys in {sys: 1})
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, r##""##);
    assert_eq!(
        run.stdout,
        r##"True True True
True
1
1
True
True
True
True
[]
TypeError
True True True
TypeError
True 1
False True
"##
    );
}

#[test]
fn sets_of_numbers_iterate_in_cpythons_order() {
    let root = directory("set-order");
    std::fs::write(
        root.join("main.py"),
        r##"print(list({4, 2}))
print(sorted(set([16, 1, 4, 8, 2]), key=lambda x: 1 <= x <= 4))
print({100, 3, 64, 7, 9, 1000, -5, 2**70, -1})
s = set()
for i in range(0, 300, 7):
    s.add(i * 37 % 101)
print(list(s))
print(list(set(range(50, 0, -3))))
print({(1, 2), (3, 4), (0, 0), (2, 1)})
print({1.5, 2.0, -0.25, 3.75, 1e300})
print(list({True, 0, 5}))
x = set([9, 17, 25, 1])
print(x.pop())
print([e for e in frozenset([33, 1, 65, 97])])
fixed = set(n for n in [8, 4, 16])
print(sorted(fixed, key=lambda x: 1 <= x <= 4))
s = set([-92, 100])
print(list(s), list(set(s)), list(frozenset(s)), list(s.copy()))
print(set(s).pop())
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, r##""##);
    assert_eq!(
        run.stdout,
        r##"[2, 4]
[8, 16, 1, 2, 4]
{64, 1180591620717411303424, 3, 100, 7, 1000, 9, -5, -1}
[0, 1, 3, 6, 8, 11, 13, 14, 16, 19, 21, 24, 26, 29, 32, 34, 37, 39, 42, 45, 47, 50, 52, 55, 57, 58, 60, 63, 65, 68, 70, 71, 73, 76, 78, 81, 83, 86, 89, 91, 94, 96, 99]
[32, 2, 35, 5, 38, 8, 41, 11, 44, 14, 47, 17, 50, 20, 23, 26, 29]
{(1, 2), (2, 1), (3, 4), (0, 0)}
{-0.25, 1.5, 2.0, 3.75, 1e+300}
[0, True, 5]
9
[65, 33, 1, 97]
[8, 16, 4]
[100, -92] [100, -92] [100, -92] [100, -92]
100
"##
    );
}

#[test]
fn os_defpath_is_the_posix_default() {
    let root = directory("os-defpath");
    std::fs::write(
        root.join("main.py"),
        r##"import os, sys, posixpath
env = {}
for k, v in os.environ.items():
    env.setdefault(k, v)
env.pop('PATH', None)
python_dir = os.path.dirname(os.path.abspath(sys.executable))
env['PATH'] = python_dir + os.pathsep + env.get('PATH', os.defpath)
print(env['PATH'].endswith(':/bin:/usr/bin'), os.defpath == posixpath.defpath)
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, r##""##);
    assert_eq!(
        run.stdout,
        r##"True True
"##
    );
}

#[test]
fn programs_the_caller_runs_are_not_started() {
    let root = directory("programs");
    std::fs::create_dir_all(root.join("sub")).unwrap();
    std::fs::write(
        root.join("main.py"),
        r#"
import subprocess
r = subprocess.run(["./tool", "a", "b"], cwd="sub", env={"WHICH": "w"}, capture_output=True, text=True)
print(r.returncode, r.stdout, r.stderr)
print(subprocess.run(["true"]).returncode)
"#,
    )
    .unwrap();
    let programs: std::rc::Rc<dyn uast_python::Programs> = std::rc::Rc::new(Tool);
    let run = ScriptRun::with_programs(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
        Some(programs),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(run.stdout, "3 true a,b w true said\n0\n");
}

#[test]
fn a_hook_asked_again_while_it_answers_answers() {
    let root = directory("nested-programs");
    std::fs::write(
        root.join("main.py"),
        "import subprocess\nprint(subprocess.run(['./gen'], capture_output=True, text=True).stdout, end='')\n",
    )
    .unwrap();
    std::fs::write(
        root.join("helper.py"),
        "import subprocess\nprint('helper', subprocess.run(['./tool'], capture_output=True, text=True).stdout)\n",
    )
    .unwrap();
    let hook = std::rc::Rc::new_cyclic(|me| Nested { me: me.clone() });
    let run = ScriptRun::with_programs(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
        Some(hook),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(run.stdout, "helper inner\n");
}

#[test]
fn a_script_given_variables_sees_them_and_passes_them_on() {
    let root = directory("given-variables");
    // `os` is not imported: the program it runs still inherits the
    // script's variables, not the process's.
    std::fs::write(
        root.join("main.py"),
        "import subprocess\nprint(subprocess.run(['./show'], capture_output=True, text=True).stdout)\n",
    )
    .unwrap();
    std::fs::write(
        root.join("env.py"),
        "import os\nprint(os.environ.get('MODE'), 'PATH' in os.environ, list(os.environ))\n",
    )
    .unwrap();
    let mut environment = uast_python::ScriptEnvironment::new(&root.to_string_lossy());
    environment.programs = Some(std::rc::Rc::new(ShowMode));
    environment.variables = Some(vec![
        ("MODE".into(), "release".into()),
        ("B".into(), "2".into()),
        ("A".into(), "1".into()),
    ]);
    let shown = ScriptRun::within(
        &root.join("main.py").to_string_lossy(),
        &[],
        environment.clone(),
    );
    let read = ScriptRun::within(&root.join("env.py").to_string_lossy(), &[], environment);
    let _ = std::fs::remove_dir_all(&root);
    let (shown, read) = (shown.unwrap(), read.unwrap());
    assert_eq!(shown.stderr, "");
    assert_eq!(shown.stdout, "release\n");
    assert_eq!(read.stdout, "release False ['A', 'B', 'MODE']\n");
}

#[test]
fn pythonpath_adds_to_where_modules_are_found() {
    // As Blink's run_with_pythonpath.py and libei's scanner.py run their
    // generators: the modules are in directories `PYTHONPATH` names,
    // relative to the working directory.
    let root = directory("pythonpath");
    std::fs::create_dir_all(root.join("lib/one")).unwrap();
    std::fs::create_dir_all(root.join("other")).unwrap();
    std::fs::create_dir_all(root.join("out")).unwrap();
    std::fs::write(root.join("lib/one/found.py"), "WHERE = 'one'\n").unwrap();
    std::fs::write(root.join("other/also.py"), "WHERE = 'other'\n").unwrap();
    std::fs::write(
        root.join("main.py"),
        "import sys, os\nimport found, also\nprint(found.WHERE, also.WHERE)\n\
         print([os.path.relpath(p, os.getcwd()) for p in sys.path[1:4]])\n",
    )
    .unwrap();
    let mut environment = uast_python::ScriptEnvironment::new(&root.join("out").to_string_lossy());
    environment.variables = Some(vec![(
        "PYTHONPATH".into(),
        format!("../lib/one::{}", root.join("other").display()),
    )]);
    let run = ScriptRun::within(&root.join("main.py").to_string_lossy(), &[], environment);
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    // The empty entry is the working directory.
    assert_eq!(run.stdout, "one other\n['../lib/one', '.', '../other']\n");
}

#[test]
fn what_the_0640_run_needed_of_the_library() {
    // Each line is what a Chromium step's script used: SPIRV-Tools' ggt.py
    // (a match's groups by subscript) and generate_registry_tables.py
    // (platform.python_version_tuple), perfetto's gen_wattson_curves.py
    // (csv.reader), Dawn's dawn_version_generator.py (what
    // parse_known_args leaves, in the order written), and pyjson5's
    // arg_parser.py (a class deriving from argparse.ArgumentParser that
    // overrides error and exit). Expected output is CPython 3.13's.
    let root = directory("run-0640");
    std::fs::write(
        root.join("main.py"),
        r#"
import argparse, csv, io, platform, re
m = re.fullmatch('^([^,]*),(.*)', 'pre,path')
print(m[1], m[2], m[0])
print(platform.python_version_tuple()[0])
print(list(csv.reader(io.StringIO('a,b\n"c,d",e\n'))))
print(list(csv.DictReader(io.StringIO('x,y\n1,2\n\n3,4,5\n'), restkey='more')))
p = argparse.ArgumentParser()
p.add_argument('action', choices=('gen', 'check'))
o, rest = p.parse_known_args(['gen', '--dawn-dir', '../d', '--version-json', 'v.json'])
print(o.action, rest)

class Bail(Exception):
    pass

class Parser(argparse.ArgumentParser):
    def __init__(self, host, **kwargs):
        super(Parser, self).__init__(**kwargs)
        self.host = host
        self.exit_status = None
        self.add_argument('-V', '--version', action='store_true')

    def parse_args(self, args=None, namespace=None):
        try:
            return super(Parser, self).parse_args(args=args, namespace=namespace)
        except Bail:
            return None

    def _print_message(self, msg, file=None):
        print('said:', msg.strip())

    def error(self, message, bailout=True):
        self.exit(2, '%s: error: %s\n' % (self.prog, message), bailout=bailout)

    def exit(self, status=0, message=None, bailout=True):
        self.exit_status = status
        if message:
            self._print_message(message)
        if bailout:
            raise Bail()

q = Parser('host', prog='tool')
print(q.parse_args(['-V']).version, q.host)
print(q.parse_args(['--nope']), q.exit_status)
print(isinstance(q, argparse.ArgumentParser), isinstance(p, argparse.ArgumentParser),
      issubclass(Parser, argparse.ArgumentParser), isinstance('p', argparse.ArgumentParser))

class Helped(Parser):
    def print_help(self, file=None):
        print('help asked')

r = Helped('host', prog='tool')
r.add_argument('--ver', action='version', version='%(prog)s 1.0')
print(r.parse_args(['--ver']), r.exit_status)
print(r.parse_args(['-h']), r.exit_status)
try:
    issubclass(42, argparse.ArgumentParser)
except TypeError as e:
    print('TypeError', e)

class Again(Parser):
    def error(self, message, bailout=True):
        # Parsing again from within: the parser is not held while this runs.
        print('again:', self.parse_known_args([])[1])
        super().error(message, bailout)

    def exit(self, status=0, message=None, bailout=True):
        print('known again:', self.parse_known_args(['x'])[1])
        super().exit(status, message, bailout)

a = Again('host', prog='tool')
a.add_argument('--ver', action='version', version='v')
print(a.parse_args(['--nope']), a.exit_status)
print(a.parse_args(['--ver']), a.exit_status)
a.add_subparsers()
try:
    a.add_subparsers()
except argparse.ArgumentError as e:
    print('ArgumentError', e)
print(list(csv.reader(['a\\\n', 'b', 'c\n'], escapechar='\\')))
print(list(csv.reader(['a,b'], quotechar=None)))
"#,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "pre path pre,path\n\
         3\n\
         [['a', 'b'], ['c,d', 'e']]\n\
         [{'x': '1', 'y': '2'}, {'x': '3', 'y': '4', 'more': ['5']}]\n\
         gen ['--dawn-dir', '../d', '--version-json', 'v.json']\n\
         True host\n\
         said: tool: error: unrecognized arguments: --nope\n\
         None 2\n\
         True True True False\n\
         said: tool 1.0\n\
         None 0\n\
         help asked\n\
         None 0\n\
         TypeError issubclass() arg 1 must be a class\n\
         again: []\n\
         known again: ['x']\n\
         said: tool: error: unrecognized arguments: --nope\n\
         None 2\n\
         said: v\n\
         known again: ['x']\n\
         None 0\n\
         ArgumentError cannot have multiple subparser arguments\n\
         [['a\\nbc']]\n\
         [['a', 'b']]\n"
    );
}

/// Strings indexed and sliced by character position, long and short, ASCII
/// and not, with more of them in turn than are remembered at once; and
/// members found by name through fields, properties and descriptors. The
/// interpreter remembers where a long string's characters start, so that a
/// parser reading `text[pos]` (pyjson5, which Blink's generators run over
/// runtime_enabled_features.json5) does not walk the string at each step.
#[test]
fn strings_are_indexed_by_character_and_members_by_name() {
    let root = directory("string-index");
    std::fs::write(
        root.join("main.py"),
        r##"texts = ['ab' * 40, 'é' + 'xy' * 30 + 'ü', 'ascii only ' * 10, 'π' * 50, 'z' * 33, 'ñ€' * 20, 'q', 'ç']
for t in texts:
    print(len(t), t[0], t[-1], t[len(t) // 2], t[3:9], t[::7][:5], t[-5:-1], t[10:3:-2], repr(t[100:]), repr(t[5:5]))
# Many strings in turn, then the first ones again.
for _ in range(2):
    for t in texts:
        print(t[-1], end='')
print()
t = texts[1]
try:
    t[len(t)]
except IndexError as e:
    print('IndexError', e)
print(t[len(t) - 1], t[-len(t)])


class Twice:
    def __get__(self, obj, owner):
        return 'described'

    def __set__(self, obj, value):
        obj.__dict__['seen'] = value


class C:
    d = Twice()
    k = 'class'

    def __init__(self):
        self.a = 1
        self.d = 5

    @property
    def p(self):
        return self.a + 1


c = C()
print(c.a, c.p, getattr(c, 'p'), c.d, c.seen, c.k, C.k)
print({'a': 1}.get('a'), {('a',): 2}[('a',)], {1: 'x', 'a': 'y', b'a': 'z'}['a'], 'a' in {'a'})
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r##"80 a b a bababa ababa baba aaaa '' ''
62 é ü x xyxyxy éxyxy xyxy yyyy '' ''
110 a   a ii onl ani o only  loi 'scii only ' ''
50 π π π ππππππ πππππ ππππ ππππ '' ''
33 z z z zzzzzz zzzzz zzzz zzzz '' ''
40 ñ € ñ €ñ€ñ€ñ ñ€ñ€ñ €ñ€ñ ññññ '' ''
1 q q q  q   '' ''
1 ç ç ç  ç   '' ''
bü πz€qçbü πz€qç
IndexError string index out of range
ü é
1 2 2 described 5 class class
1 2 y True
"##
    );
}

/// An object of a class extending a host value (a `str` subclass, as
/// Blink's web_idl `Identifier` is) hashes as that value unless its class
/// says otherwise: equal ones are one key, and the plain value finds it.
/// ir_builder.py's `iter_ops[Identifier('entries')]` raised KeyError for
/// build_web_idl_database.py (Erica's run, 2026-11-14).
#[test]
fn objects_extending_host_values_are_keys_by_value() {
    let root = directory("host-subclass-keys");
    std::fs::write(
        root.join("main.py"),
        r##"class Identifier(str):
    pass


class Number(int):
    pass


class Pair(tuple):
    pass


class Loud(str):
    def __hash__(self):
        return 7


def operations():
    return {
        Identifier('forEach'): 1,
        Identifier('entries'): 2,
        Identifier('keys'): 3,
    }


ops = operations()
ops[Identifier('entries')] += 10
print(ops[Identifier('entries')], ops['keys'], Identifier('keys') in ops, 'forEach' in ops)
print([type(k).__name__ for k in ops], list(ops.values()))
plain = {'a': 1, 2: 'two', (1, 2): 'pair'}
print(plain[Identifier('a')], plain[Number(2)], plain[Pair((1, 2))])
seen = {Identifier('x'), 'y', Number(3)}
print(Identifier('y') in seen, 'x' in seen, 3 in seen, len(seen | {'x', Identifier('y')}))
d = {}
d[Identifier('k')] = 1
d['k'] = 2
d[Identifier('k')] = 3
print(len(d), d, type(list(d)[0]).__name__)
print({Loud('a'): 1}.get(Loud('a')), {Loud('a'): 1}.get('a'))
print(hash(Identifier('q')) == hash('q'), hash(Number(5)) == hash(5))
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r##"12 3 True True
['Identifier', 'Identifier', 'Identifier'] [1, 12, 3]
1 two pair
True True True 3
1 {'k': 3} Identifier
1 None
True True
"##
    );
}

/// Review of #258: a frozenset holding such an object is a key by its
/// contents (Codex); a class naming a host hash for itself
/// (`__hash__ = object.__hash__`) keeps its objects keys by identity (Codex
/// and Devin); and `set.pop` removes an element hashed by its class even
/// after it was numbered again as a key elsewhere (Devin).
#[test]
fn host_value_keys_in_frozensets_named_hashes_and_popped_sets() {
    let root = directory("host-subclass-review");
    std::fs::write(
        root.join("main.py"),
        r##"class Identifier(str):
    pass


class Own(str):
    __hash__ = object.__hash__


class Keyed:
    def __init__(self, name):
        self.name = name

    def __hash__(self):
        return hash(self.name)

    def __eq__(self, other):
        return isinstance(other, Keyed) and other.name == self.name


x = Identifier('a')
print({frozenset([x]): 1}[frozenset([x])], {frozenset([x]): 1}[frozenset(['a'])])
print(frozenset([x]) == frozenset(['a']), hash(frozenset([x])) == hash(frozenset(['a'])))
first, second = Own('x'), Own('x')
d = {first: 1, second: 2}
print(len(d), d[first], d[second], first == second, 'x' in d)
a = Identifier('x')
s = {a}
other = {Identifier('x'): 1}
print(other[a])
s.pop()
print(len(s))
k = Keyed('n')
ks = {k}
elsewhere = {Keyed('n'): 1, Keyed('m'): 2}
print(elsewhere[k], elsewhere[Keyed('m')])
ks.pop()
print(len(ks))
many = {Keyed(str(i)) for i in range(5)}
lookups = {Keyed(str(i)): i for i in range(5)}
print(sorted(lookups[e] for e in many))
while many:
    many.pop()
print(len(many))
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r##"1 1
True True
2 1 2 True False
1
0
1 2
0
[0, 1, 2, 3, 4]
0
"##
    );
}

/// `x.__hash__` is none for a value Python cannot hash (a list, a dict, a
/// set, an object whose class defines equality but no hash) and `hash`
/// bound to it otherwise, as Blink's web_idl make_copy.py reads it to know
/// what it can memoize (Erica's run, 2026-11-14).
#[test]
fn values_have_a_hash_member_or_none() {
    let root = directory("hash-member");
    std::fs::write(
        root.join("main.py"),
        r##"class C:
    pass
class D:
    def __eq__(self, o):
        return True
for v in ([1], (1,), {1}, frozenset([1]), {'a': 1}, bytearray(b'x'), 'a', b'a', 1, 1.5, None, True, C(), D(), len):
    h = v.__hash__
    print(type(v).__name__, h is None, (h() == hash(v)) if h is not None else '-')
print(list.__hash__ is None, tuple.__hash__ is None, C.__hash__ is None, D.__hash__ is None)


def copy(obj, memo):
    if obj is None or isinstance(obj, (bool, int, float, str)):
        return obj
    memoizable = obj.__hash__ is not None
    if memoizable and obj in memo:
        return memo[obj]
    if isinstance(obj, (list, tuple, set, frozenset)):
        made = type(obj)(copy(x, memo) for x in obj)
    elif isinstance(obj, dict):
        made = type(obj)((copy(k, memo), copy(v, memo)) for k, v in obj.items())
    else:
        made = obj
    if memoizable:
        memo[obj] = made
    return made


memo = {}
data = {'a': [1, (2, 3)], 'b': frozenset([4]), 'c': (5, 6), 'd': [[7]]}
copied = copy(data, memo)
print(copied == data, copied is not data, copied['a'] is not data['a'], len(memo))
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r##"list True -
tuple False True
set True -
frozenset False True
dict True -
bytearray True -
str False True
bytes False True
int False True
float False True
NoneType False True
bool False True
C False True
D True -
builtin_function_or_method False True
True False False True
True True True 3
"##
    );
}

/// Review of #261 (Codex): `super().__hash__()` is the base class's; a
/// `str` or `tuple` subclass defining `__eq__` alone has no hash;
/// `collections.abc.Hashable` refuses a value whose `__hash__` is None; and
/// `bool.__hash__` is the type's, called with the value.
#[test]
fn hash_members_through_super_eq_subclasses_hashable_and_bool() {
    let root = directory("hash-member-review");
    std::fs::write(
        root.join("main.py"),
        r##"from collections.abc import Hashable


class Base:
    def __hash__(self):
        return 41


class Child(Base):
    def __hash__(self):
        return super().__hash__() + 1


class Plain:
    pass


class Sub(Plain):
    def __hash__(self):
        return super().__hash__() == object.__hash__(self)


class EqStr(str):
    def __eq__(self, other):
        return str.__eq__(self, other)


class EqTuple(tuple):
    def __eq__(self, other):
        return tuple.__eq__(self, other)


print(hash(Child()), Sub().__hash__())
print(EqStr('a').__hash__ is None, EqTuple((1,)).__hash__ is None)
print(isinstance([], Hashable), isinstance({}, Hashable), isinstance((), Hashable), isinstance('a', Hashable), isinstance(Plain(), Hashable))
print(bool.__hash__(True) == hash(True), int.__hash__(5) == hash(5), str.__hash__('a') == hash('a'))
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r##"42 True
True True
False False True True True
True True True
"##
    );
}

/// Review of #261 (Devin): whatever a class sets `__eq__` to (a static
/// method, `object.__eq__`, None), or inherits it as, leaves its objects
/// no hash unless a class before sets `__hash__`; a module, a key by
/// identity, keeps its hash.
#[test]
fn any_equality_a_class_sets_leaves_no_hash_but_modules_keep_theirs() {
    let root = directory("hash-member-eq");
    std::fs::write(
        root.join("main.py"),
        r##"import os


class Static:
    __eq__ = staticmethod(lambda a, b: True)


class ObjectEq:
    __eq__ = object.__eq__


class NoEq:
    __eq__ = None


class Plain:
    pass


class Inherits(ObjectEq):
    pass


class Restores(ObjectEq):
    __hash__ = object.__hash__


class Name(str):
    pass


for cls in (Static, ObjectEq, NoEq, Plain, Inherits, Restores, Name):
    obj = cls() if cls is not Name else Name('x')
    print(cls.__name__, cls.__hash__ is None, obj.__hash__ is None)
for cls in (type('A', (str, NoEq), {}), type('B', (NoEq, str), {}),
            type('F', (str, Static), {}), type('G', (Static, str), {})):
    print(cls.__name__, cls('x').__hash__ is None)
print(os.__hash__ is None, {os: 1}[os])
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r##"Static True True
ObjectEq True True
NoEq True True
Plain False False
Inherits True True
Restores False False
Name False False
A False
B True
F False
G True
False 1
"##
    );
}

/// A subclass's own `__init__` calls its builtin base's (`str.__init__(self)`
/// in Blink's web_idl exposure.py): an immutable base's does nothing, a
/// list or set is filled again, a dict updated.
#[test]
fn builtin_bases_have_an_init_for_subclasses_to_call() {
    let root = directory("builtin-init");
    std::fs::write(
        root.join("main.py"),
        r##"class Features:
    ctx = {"A"}

    @classmethod
    def is_context_dependent(cls, name):
        return name in cls.ctx


class Feature(str):
    def __new__(cls, value):
        return str.__new__(cls, value)

    def __init__(self, value):
        str.__init__(self)
        self._ctx = Features.is_context_dependent(self)

    @property
    def ctx(self):
        return self._ctx


fs = [Feature(n) for n in ("B", "A")]
print([(f, f.ctx) for f in sorted(fs)], {fs[1]: 1}["A"], "A" in set(fs))


class L(list):
    def __init__(self, v):
        list.__init__(self, v)
        list.__init__(self, [9])


class S(set):
    def __init__(self, v):
        set.__init__(self, v)


class I(int):
    def __init__(self, v):
        int.__init__(self)
        super().__init__()


class D(dict):
    def __init__(self, *a, **k):
        dict.__init__(self, *a, **k)
        dict.__init__(self, b=2)


print(L([1, 2]), sorted(S([3, 1])), I(4) + 1, D(a=1), hasattr(str, "__init__"))
for call in (lambda: list.__init__(42), lambda: dict.__init__(42), lambda: set.__init__(frozenset()),
             lambda: list.__init__([0], [1], [2]), lambda: set.__init__(set(), [1], x=1), lambda: list.__init__([], x=1)):
    try:
        call()
        print("ok")
    except TypeError:
        print("TypeError")
x = [5]
try:
    list.__init__(x, [1], [2])
except TypeError:
    pass
print(x)
import sys
dict.__init__(sys.__dict__, uast_probe=1)
print(sys.uast_probe)
import types
m = types.ModuleType("m")
m.update = 0
dict.__init__(m.__dict__, x=1)
print(m.x)
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "[('A', True), ('B', False)] 1 True\n[9] [1, 3] 5 {'a': 1, 'b': 2} True\n\
         TypeError\nTypeError\nTypeError\nTypeError\nTypeError\nTypeError\n[5]\n1\n1\n"
    );
}

/// `in` on an object whose class has no `__contains__` searches what it
/// iterates (or indexes from 0), stopping at the first equal element, as
/// Blink's web_idl does with its OverloadGroup.
#[test]
fn membership_searches_objects_that_iterate_or_index() {
    let root = directory("membership-by-iteration");
    std::fs::write(
        root.join("main.py"),
        r##"class Base(object):
    pass


class G(Base):
    def __init__(self, items):
        self._items = tuple(items)

    def __getitem__(self, index):
        return self._items[index]

    def __iter__(self):
        return iter(self._items)

    def __len__(self):
        return len(self._items)


class OnlyGetitem:
    def __getitem__(self, index):
        if index >= 3:
            raise IndexError(index)
        return index * 2


class Counted:
    def __init__(self):
        self.calls = 0

    def __iter__(self):
        self.calls += 1
        return iter([1, 2])


g = G([1, "a"])
print(1 in g, "a" in g, 3 in g, 3 not in g)
print(4 in OnlyGetitem(), 5 in OnlyGetitem())
c = Counted()
print(2 in c, c.calls)
try:
    print(1 in Base())
except TypeError as e:
    print("TypeError", e)
class D(dict):
    def __iter__(self):
        return iter(["z"])
class S(str):
    def __iter__(self):
        return iter(["q"])
class L(list):
    def __iter__(self):
        return iter([9])
print('a' in D(a=1), 'z' in D(a=1), 'b' in S('abc'), 'q' in S('abc'), 1 in L([1]), 9 in L([1]))
class G:
    def __init__(self):
        self.it = iter([1, 2, 3])
    def __iter__(self):
        return self.it
g = G()
print(1 in g, list(g.it))
class N(int):
    def __iter__(self):
        return iter([1])
print(1 in N(0), 0 in N(0))
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "True True False True\nTrue False\nTrue 1\nTypeError argument of type 'Base' is not iterable\n\
         True False True False True False\nTrue [2, 3]\nTrue False\n"
    );
}

/// `hash()` of a tuple or a frozen set holding objects hashed by their class
/// comes from those objects' own hashes, so that equal objects whose class
/// hashes them by such a tuple (web_idl's `hash((self.__class__, ...))`)
/// hash alike and sets of them compare equal.
#[test]
fn tuples_of_class_hashed_objects_hash_by_their_elements() {
    let root = directory("tuple-hash-of-objects");
    std::fs::write(
        root.join("main.py"),
        r##"class Simple(object):
    def __init__(self, name):
        self.name = name

    def __eq__(self, other):
        return isinstance(other, Simple) and self.name == other.name

    def __hash__(self):
        return hash(self.name)


class Sequence(object):
    def __init__(self, element_type):
        self.element_type = element_type

    def __eq__(self, other):
        return (self.__class__ == other.__class__
                and self.element_type == other.element_type)

    def __hash__(self):
        return hash((self.__class__, self.element_type))


a, b = Simple("double"), Simple("double")
print(hash((a,)) == hash((b,)), hash((Simple, a, "x")) == hash((Simple, b, "x")))
print(hash(((a, 2), "z")) == hash(((b, 2), "z")))
print(hash(frozenset([a])) == hash(frozenset([b])))
print(hash(Sequence(a)) == hash(Sequence(b)))
left = {Sequence(Simple("double")), Simple("long")}
right = {Simple("long"), Sequence(Simple("double"))}
print(left == right, Sequence(b) in left)
print({(a, 1): "found"}[(b, 1)], (b, 1) in {(a, 1)})


class Counted(object):
    calls = 0

    def __eq__(self, other):
        return isinstance(other, Counted)

    def __hash__(self):
        Counted.calls += 1
        return 7


nested = Counted()
for _ in range(20):
    nested = Sequence(nested)
hash(nested)
hash((nested, frozenset([Sequence(Counted())])))
print(Counted.calls)


class Frozen(frozenset):
    pass


class Pair(tuple):
    pass


print(hash((Frozen([1]),)) == hash((Frozen([1]),)),
      hash((Pair((a, 1)),)) == hash((Pair((b, 1)),)),
      hash(Frozen([a])) == hash(Frozen([b])))


class Item(object):
    def __eq__(self, other):
        return isinstance(other, Item)

    def __hash__(self):
        return 7


p = Pair((Item(),))
before = hash((p,))
hash(p)
print(before == hash((p,)), hash((p,)) == hash((Pair((Item(),)),)))
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "True True\nTrue\nTrue\nTrue\nTrue True\nfound True\n3\nTrue True True\nTrue True\n"
    );
}

/// `pickle` writes an object of a class extending a builtin type as that
/// class (web_idl's `Identifier(str)` stays an `Identifier`), and writes a
/// string once however many objects use it, as CPython's memo of interned
/// names does: attribute names are not written again for every object.
#[test]
fn pickles_keep_builtin_subclasses_and_write_each_string_once() {
    let root = directory("pickle-subclasses-and-strings");
    std::fs::write(
        root.join("main.py"),
        r##"import pickle


class Identifier(str):
    pass


class Pair(tuple):
    pass


class Tagged(list):
    pass


class Named(object):
    def __init__(self, identifier):
        self._identifier = identifier
        self._extended_attributes = {}


tagged = Tagged([1, 2])
tagged.tag = "t"
data = [Identifier("abc"), Named(Identifier("q")), Pair((1, 2)), tagged,
        frozenset(["a"]), {3}, b"zz", [Named(Identifier("n%d" % i)) for i in range(40)]]
blob = pickle.dumps(data)
back = pickle.loads(blob)
print([type(v).__name__ for v in back[:7]], type(back[1]._identifier).__name__)
print(back[0] == "abc", back[2], back[3], back[3].tag, back[4], back[5], back[6])
print(back[7][39]._identifier, type(back[7][39]._identifier).__name__)
print(blob[:2] == b"\x80\x04", blob.count(b"_extended_attributes"), blob.count(b"Identifier"))

from collections import namedtuple


class Label(str):
    def __str__(self):
        return "display"


class Point(namedtuple("PointBase", "x y")):
    pass


class Fixed(tuple):
    @staticmethod
    def __getnewargs__():
        return ((7, 8),)


items = []
pair = Pair((items,))
items.append(pair)
v = pickle.loads(pickle.dumps([pair, "after", "after", [], Label("stored"), Point(1, 2)]))
print(type(v[0]).__name__, v[0][0][0] is v[0], v[1:4], type(v[4]).__name__, v[4] == "stored",
      type(v[5]).__name__, v[5].x, v[5].y)
print(pickle.loads(pickle.dumps(Fixed((1, 2)))))
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "['Identifier', 'Named', 'Pair', 'Tagged', 'frozenset', 'set', 'bytes'] Identifier\n\
         True (1, 2) [1, 2] t frozenset({'a'}) {3} b'zz'\n\
         n39 Identifier\n\
         True 1 1\n\
         Pair True ['after', 'after', []] Label True Point 1 2\n(7, 8)\n"
    );
}

/// `importlib.metadata` finds the distributions on sys.path by their
/// `*.dist-info` directories, with their metadata and entry points, as
/// Mako's `from importlib import metadata` and plugin lookup use it.
#[test]
fn importlib_metadata_finds_distributions_on_the_path() {
    let root = directory("importlib-metadata");
    let info = root.join("site").join("Demo_Pkg-1.2.dist-info");
    std::fs::create_dir_all(&info).unwrap();
    std::fs::write(
        info.join("METADATA"),
        "Metadata-Version: 2.1\nName: Demo-Pkg\nVersion: 1.2\nRequires-Dist: six\n\nLong text.\n",
    )
    .unwrap();
    std::fs::write(
        info.join("entry_points.txt"),
        "[mako.cache]\nbeaker = os.path:join\n\n[console_scripts]\ndemo = os:getcwd\n",
    )
    .unwrap();
    std::fs::write(
        root.join("main.py"),
        r##"import os
import sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "site"))
from importlib import metadata as importlib_metadata
ep = importlib_metadata.entry_points()
print(hasattr(ep, "select"))
sel = ep.select(group="mako.cache")
print([(e.name, e.value, e.group) for e in sel], sel["beaker"].load().__name__)
print(importlib_metadata.version("demo_pkg"), importlib_metadata.metadata("Demo-Pkg")["Name"],
      importlib_metadata.requires("demo-pkg"))
print(len(importlib_metadata.entry_points(group="nothing")),
      importlib_metadata.entry_points(group="console_scripts")["demo"].module)
try:
    importlib_metadata.version("not-installed")
except importlib_metadata.PackageNotFoundError as e:
    print("PackageNotFoundError", e, isinstance(e, ImportError))
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "True\n[('beaker', 'os.path:join', 'mako.cache')] join\n1.2 Demo-Pkg ['six']\n0 os\n\
         PackageNotFoundError No package metadata was found for not-installed True\n"
    );
}

/// `importlib.metadata` reads RECORD as CSV into `PackagePath`s with their
/// hashes and sizes (leaving out files that are gone), finds an
/// `*.egg-info` file and distributions inside a zip archive on the path,
/// gives requires.txt sections as markers, falls back to SOURCES.txt,
/// keeps repeatable headers as lists in `json`, and infers top-level
/// packages from the files, all as CPython 3.13 does.
#[test]
fn importlib_metadata_reads_records_eggs_and_archives() {
    let root = directory("importlib-metadata-records");
    std::fs::write(
        root.join("main.py"),
        r##"import os, sys, zipfile
root = os.path.dirname(os.path.abspath(__file__))
site = os.path.join(root, "site")
info = os.path.join(site, "Demo_Pkg-1.2.dist-info")
os.makedirs(info)
open(os.path.join(info, "METADATA"), "w").write("Metadata-Version: 2.1\nName: Demo-Pkg\nVersion: 1.2\nRequires-Dist: six\nKeywords: a b\n\nLong text.\n")
open(os.path.join(info, "RECORD"), "w").write('demo/__init__.py,sha256=abc,12\n"demo/a,b.txt",,\nDemo_Pkg-1.2.dist-info/RECORD,,\n')
os.makedirs(os.path.join(site, "demo"))
open(os.path.join(site, "demo", "__init__.py"), "w").write("x = 1\n")
open(os.path.join(site, "demo", "a,b.txt"), "w").write("ab")
os.makedirs(os.path.join(site, "old_egg"))
open(os.path.join(site, "old_egg", "__init__.py"), "w").write("")
egg = os.path.join(site, "Old_Egg-0.1.egg-info")
os.makedirs(egg)
open(os.path.join(egg, "PKG-INFO"), "w").write("Metadata-Version: 1.1\nName: Old-Egg\nVersion: 0.1\n")
open(os.path.join(egg, "requires.txt"), "w").write("six\n\n[fast]\ncython\n\n[web:python_version < \"3\"]\nold\n\n[:sys_platform == \"win32\"]\npywin32\n")
open(os.path.join(egg, "SOURCES.txt"), "w").write("setup.py\nold_egg/__init__.py\n")
open(os.path.join(site, "Flat-3.0.egg-info"), "w").write("Metadata-Version: 1.0\nName: Flat\nVersion: 3.0\n")
z = zipfile.ZipFile(os.path.join(root, "zipped.zip"), "w")
z.writestr("Zipped-2.0.dist-info/METADATA", "Metadata-Version: 2.1\nName: Zipped\nVersion: 2.0\n")
z.writestr("Zipped-2.0.dist-info/entry_points.txt", "[mako.cache]\nz = os:getcwd\n")
z.writestr("Zipped-2.0.dist-info/RECORD", "zipped/__init__.py,,\nZipped-2.0.dist-info/RECORD,,\n")
z.writestr("zipped/__init__.py", "z = 2\r\ny = 3\rx = 4\n")
z.close()
here = root
sys.path.insert(0, os.path.join(here, "site"))
sys.path.insert(1, os.path.join(here, "zipped.zip"))
from importlib import metadata as md
files = md.files("demo-pkg")
print([str(f) for f in files], files[0].hash.mode, files[0].hash.value, files[0].size, files[1].hash, files[1].size)
print(files[0].read_text(), os.path.isfile(files[0].locate()))
print(md.version("zipped"), [e.name for e in md.entry_points(group="mako.cache")])
print(md.version("flat"), md.metadata("Flat")["Name"])
print(md.requires("old-egg"))
print([str(f) for f in md.files("old-egg")])
j = md.metadata("demo-pkg").json
print(j["requires_dist"], j["keywords"], j["name"])
print(sorted((k, v) for k, v in md.packages_distributions().items() if k in ("demo", "old_egg")))
zf = md.files("zipped")
print([str(f) for f in zf], repr(zf[0].read_text()), zf[0].read_binary(), repr(zf[0].read_text(encoding=None)))
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "['demo/__init__.py', 'demo/a,b.txt', 'Demo_Pkg-1.2.dist-info/RECORD'] sha256 abc 12 None None\nx = 1\n True\n2.0 ['z']\n3.0 Flat\n['six', 'cython; extra == \"fast\"', 'old; (python_version < \"3\") and extra == \"web\"', 'pywin32; sys_platform == \"win32\"']\n['old_egg/__init__.py']\n['six'] ['a', 'b'] Demo-Pkg\n[('demo', ['Demo-Pkg']), ('old_egg', ['Old-Egg'])]\n['zipped/__init__.py', 'Zipped-2.0.dist-info/RECORD'] 'z = 2\\ny = 3\\nx = 4\\n' b'z = 2\\r\\ny = 3\\rx = 4\\n' 'z = 2\\ny = 3\\nx = 4\\n'\n"
    );
}

#[test]
fn string_formatter_subclasses_choose_each_fields_value() {
    // As Blink's bind_gen does: a Formatter whose get_value leaves unknown
    // names as `{name}`. Also parse(), fields with attributes and keys,
    // nested specs, numbering, and CPython's errors.
    let root = directory("string-formatter");
    std::fs::write(root.join("main.py"), r##"import string
F = string.Formatter()
for s in ["a{{b}}c", "x{0}y{1!r:>{2}}z", "{}", "{a[0].b}", "{a[:]!s}", "plain", "{:{}}", "{0[x]}", "{ab:}", "${class_name}<{}>", "a}}", "{!r}", "{x!r:}", "{0:{1}{2}}"]:
    print(repr(s), list(F.parse(s)))
for bad in ["a}", "{", "{x", "{0!}", "{0!rr}", "a{0!r", "{[}", "{0:{1:{2:{3}}}}", "{a{b}", "{0:>10", "{0:{1}", "{a[{]}", "{0!r:", "{a}b{", "{:}}}"]:
    try:
        print(repr(bad), list(F.parse(bad)))
    except ValueError as e:
        print(repr(bad), "ValueError", e)

class T(string.Formatter):
    def get_value(self, key, args, kwargs):
        if isinstance(key, int):
            return args[key]
        v = kwargs.get(key)
        return "{" + key + "}" if v is None else v
t = T()
print(t.format("bindings::V8InterfaceBridge<${class_name}, {}>", "V8Foo"))
print(t.format("{a}{0}{b:>{w}}", 1, a="A", w=4))
class O:
    b = [10, 20]
print(F.format("{0.b[1]}|{x[k]}|{0.b[0]:04d}|{!r:>6}", O(), "s", x={'k': 'v'}) if False else F.format("{0.b[1]}|{x[k]}|{0.b[0]:04d}|{1!r:>6}", O(), "s", x={'k': 'v'}))
for bad in [("{}{0}", (1,)), ("{0}{}", (1,)), ("{0:{1:{2:{3}}}}", (1, 2, 3, 4)), ("{0!x}", (1,)), ("{a.}", ()), ("{0[}", (1,))]:
    try:
        print(F.format(bad[0], *bad[1], a=1))
    except (ValueError, KeyError, IndexError, AttributeError) as e:
        print(type(e).__name__, e)
class U(string.Formatter):
    def check_unused_args(self, used, args, kwargs):
        print("used", sorted(map(str, used)))
U().format("{0}{x}{y.real}", 1, 2, x=3, y=4)
print(string.Formatter().vformat("{0}-{k}", (5,), {"k": 6}))
"##).unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "'a{{b}}c' [('a{', None, None, None), ('b}', None, None, None), ('c', None, None, None)]\n'x{0}y{1!r:>{2}}z' [('x', '0', '', None), ('y', '1', '>{2}', 'r'), ('z', None, None, None)]\n'{}' [('', '', '', None)]\n'{a[0].b}' [('', 'a[0].b', '', None)]\n'{a[:]!s}' [('', 'a[:]', '', 's')]\n'plain' [('plain', None, None, None)]\n'{:{}}' [('', '', '{}', None)]\n'{0[x]}' [('', '0[x]', '', None)]\n'{ab:}' [('', 'ab', '', None)]\n'${class_name}<{}>' [('$', 'class_name', '', None), ('<', '', '', None), ('>', None, None, None)]\n'a}}' [('a}', None, None, None)]\n'{!r}' [('', '', '', 'r')]\n'{x!r:}' [('', 'x', '', 'r')]\n'{0:{1}{2}}' [('', '0', '{1}{2}', None)]\n'a}' ValueError Single '}' encountered in format string\n'{' ValueError Single '{' encountered in format string\n'{x' ValueError expected '}' before end of string\n'{0!}' ValueError unmatched '{' in format spec\n'{0!rr}' ValueError expected ':' after conversion specifier\n'a{0!r' ValueError unmatched '{' in format spec\n'{[}' ValueError expected '}' before end of string\n'{0:{1:{2:{3}}}}' [('', '0', '{1:{2:{3}}}', None)]\n'{a{b}' ValueError unexpected '{' in field name\n'{0:>10' ValueError unmatched '{' in format spec\n'{0:{1}' ValueError unmatched '{' in format spec\n'{a[{]}' [('', 'a[{]', '', None)]\n'{0!r:' ValueError unmatched '{' in format spec\n'{a}b{' ValueError Single '{' encountered in format string\n'{:}}}' [('', '', '', None), ('}', None, None, None)]\nbindings::V8InterfaceBridge<${class_name}, V8Foo>\nA1 {b}\n20|v|0010|   's'\nValueError cannot switch from manual field specification to automatic field numbering\nValueError cannot switch from manual field specification to automatic field numbering\nValueError Max string recursion exceeded\nValueError Unknown conversion specifier x\nValueError Empty attribute in format string\nValueError expected '}' before end of string\nused ['0', 'x', 'y']\n5-6\n"
    );
}

#[test]
fn ast_reads_every_statement_as_cpython_does() {
    let root = directory("ast-statements");
    std::fs::write(root.join("main.py"), r##"SRC = '@dec\ndef f(a, b=1, /, c=2, *args, d, e=3, **kw) -> int:\n    global g\n    nonlocal h\n    x = y = 1\n    x, *y = z\n    x += 1\n    x: int = 2\n    del x[0], y\n    assert x, "m"\n    raise E from c\n    return lambda q, *r, s=1: q\nclass C(B, metaclass=M):\n    pass\nif a:\n    pass\nelif b:\n    pass\nelse:\n    pass\nfor i, j in k:\n    continue\nelse:\n    break\nwhile t:\n    pass\nwith open(f) as g, h:\n    pass\ntry:\n    pass\nexcept (A, B) as e:\n    pass\nexcept C:\n    pass\nelse:\n    pass\nfinally:\n    pass\nimport a.b as c, d\nfrom ..m import (n as o, p)\nfrom q import *\n[x for x in y if x for z in x]\n{k: v for k, v in d}\n{s for s in t}\n(g for g in h)\nf"a{b!r:>{w}}c"\na[1:2, ::3]\nawait x\nyield\nyield from x\n(n := 1)\na and b and c\nnot a\nprint(*a, **k)\nasync def af():\n    async for a in b:\n        pass\n    async with c as d:\n        pass\n'
import ast, sys
src = SRC
t = ast.parse(src)
for stmt in t.body:
    print(ast.dump(stmt))
for e in ["a[1:2, ::3]", "a[1,]", "a[x]", "f(x for x in y)", "f'a{b!r:>{w}}c'", "'x' 'y'", "(a and b) and c", "a and b and c or d", "-x ** 2", "lambda: 0", "{**a, 'b': 1}", "[*a, b]", "x if y else z", "not a in b", "a < b < c", "u'q'", "b'z'", "f'{x}{y}'", "f'{a=}{ b = !s}{c=:>3}{d=!r:<2}'", "list[T]"]:
    print(ast.dump(ast.parse(e, mode="eval")))
for code in ["@d\n@e(1)\ndef g():\n    pass\n", "@d\nclass K:\n    pass\n"]:
    made = ast.parse(code).body[0]
    print(made.lineno, made.col_offset, made.end_lineno, [x.lineno for x in made.decorator_list])
print(ast.dump(ast.parse("def f[T: int, *Ts, **P](): pass\nclass C[T]: pass\ntype X[T] = list[T]\ntype Y = int\n")))
import _ast
m = compile("def foo(): pass\nx = 'mako'\n", "<unknown>", "exec", _ast.PyCF_ONLY_AST)
print(type(m).__name__, type(m.body[0]).__name__, m.body[1].targets[0].id, isinstance(m.body[1].targets[0].ctx, _ast.Store))
import timeit
ns = {'y': 5}
timeit.Timer("x = y + 1", "z = 2", globals=ns).timeit(3)
print(sorted(k for k in ns if k != '__builtins__'))
print(type(timeit.default_timer()).__name__, timeit.timeit("x = 1", number=10) >= 0, timeit.Timer(lambda: None).repeat(2, 3).__len__())
"##).unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "FunctionDef(name='f', args=arguments(posonlyargs=[arg(arg='a'), arg(arg='b')], args=[arg(arg='c')], vararg=arg(arg='args'), kwonlyargs=[arg(arg='d'), arg(arg='e')], kw_defaults=[None, Constant(value=3)], kwarg=arg(arg='kw'), defaults=[Constant(value=1), Constant(value=2)]), body=[Global(names=['g']), Nonlocal(names=['h']), Assign(targets=[Name(id='x', ctx=Store()), Name(id='y', ctx=Store())], value=Constant(value=1)), Assign(targets=[Tuple(elts=[Name(id='x', ctx=Store()), Starred(value=Name(id='y', ctx=Store()), ctx=Store())], ctx=Store())], value=Name(id='z', ctx=Load())), AugAssign(target=Name(id='x', ctx=Store()), op=Add(), value=Constant(value=1)), AnnAssign(target=Name(id='x', ctx=Store()), annotation=Name(id='int', ctx=Load()), value=Constant(value=2), simple=1), Delete(targets=[Subscript(value=Name(id='x', ctx=Load()), slice=Constant(value=0), ctx=Del()), Name(id='y', ctx=Del())]), Assert(test=Name(id='x', ctx=Load()), msg=Constant(value='m')), Raise(exc=Name(id='E', ctx=Load()), cause=Name(id='c', ctx=Load())), Return(value=Lambda(args=arguments(args=[arg(arg='q')], vararg=arg(arg='r'), kwonlyargs=[arg(arg='s')], kw_defaults=[Constant(value=1)]), body=Name(id='q', ctx=Load())))], decorator_list=[Name(id='dec', ctx=Load())], returns=Name(id='int', ctx=Load()))\nClassDef(name='C', bases=[Name(id='B', ctx=Load())], keywords=[keyword(arg='metaclass', value=Name(id='M', ctx=Load()))], body=[Pass()])\nIf(test=Name(id='a', ctx=Load()), body=[Pass()], orelse=[If(test=Name(id='b', ctx=Load()), body=[Pass()], orelse=[Pass()])])\nFor(target=Tuple(elts=[Name(id='i', ctx=Store()), Name(id='j', ctx=Store())], ctx=Store()), iter=Name(id='k', ctx=Load()), body=[Continue()], orelse=[Break()])\nWhile(test=Name(id='t', ctx=Load()), body=[Pass()])\nWith(items=[withitem(context_expr=Call(func=Name(id='open', ctx=Load()), args=[Name(id='f', ctx=Load())]), optional_vars=Name(id='g', ctx=Store())), withitem(context_expr=Name(id='h', ctx=Load()))], body=[Pass()])\nTry(body=[Pass()], handlers=[ExceptHandler(type=Tuple(elts=[Name(id='A', ctx=Load()), Name(id='B', ctx=Load())], ctx=Load()), name='e', body=[Pass()]), ExceptHandler(type=Name(id='C', ctx=Load()), body=[Pass()])], orelse=[Pass()], finalbody=[Pass()])\nImport(names=[alias(name='a.b', asname='c'), alias(name='d')])\nImportFrom(module='m', names=[alias(name='n', asname='o'), alias(name='p')], level=2)\nImportFrom(module='q', names=[alias(name='*')], level=0)\nExpr(value=ListComp(elt=Name(id='x', ctx=Load()), generators=[comprehension(target=Name(id='x', ctx=Store()), iter=Name(id='y', ctx=Load()), ifs=[Name(id='x', ctx=Load())], is_async=0), comprehension(target=Name(id='z', ctx=Store()), iter=Name(id='x', ctx=Load()), is_async=0)]))\nExpr(value=DictComp(key=Name(id='k', ctx=Load()), value=Name(id='v', ctx=Load()), generators=[comprehension(target=Tuple(elts=[Name(id='k', ctx=Store()), Name(id='v', ctx=Store())], ctx=Store()), iter=Name(id='d', ctx=Load()), is_async=0)]))\nExpr(value=SetComp(elt=Name(id='s', ctx=Load()), generators=[comprehension(target=Name(id='s', ctx=Store()), iter=Name(id='t', ctx=Load()), is_async=0)]))\nExpr(value=GeneratorExp(elt=Name(id='g', ctx=Load()), generators=[comprehension(target=Name(id='g', ctx=Store()), iter=Name(id='h', ctx=Load()), is_async=0)]))\nExpr(value=JoinedStr(values=[Constant(value='a'), FormattedValue(value=Name(id='b', ctx=Load()), conversion=114, format_spec=JoinedStr(values=[Constant(value='>'), FormattedValue(value=Name(id='w', ctx=Load()), conversion=-1)])), Constant(value='c')]))\nExpr(value=Subscript(value=Name(id='a', ctx=Load()), slice=Tuple(elts=[Slice(lower=Constant(value=1), upper=Constant(value=2)), Slice(step=Constant(value=3))], ctx=Load()), ctx=Load()))\nExpr(value=Await(value=Name(id='x', ctx=Load())))\nExpr(value=Yield())\nExpr(value=YieldFrom(value=Name(id='x', ctx=Load())))\nExpr(value=NamedExpr(target=Name(id='n', ctx=Store()), value=Constant(value=1)))\nExpr(value=BoolOp(op=And(), values=[Name(id='a', ctx=Load()), Name(id='b', ctx=Load()), Name(id='c', ctx=Load())]))\nExpr(value=UnaryOp(op=Not(), operand=Name(id='a', ctx=Load())))\nExpr(value=Call(func=Name(id='print', ctx=Load()), args=[Starred(value=Name(id='a', ctx=Load()), ctx=Load())], keywords=[keyword(value=Name(id='k', ctx=Load()))]))\nAsyncFunctionDef(name='af', args=arguments(), body=[AsyncFor(target=Name(id='a', ctx=Store()), iter=Name(id='b', ctx=Load()), body=[Pass()]), AsyncWith(items=[withitem(context_expr=Name(id='c', ctx=Load()), optional_vars=Name(id='d', ctx=Store()))], body=[Pass()])])\nExpression(body=Subscript(value=Name(id='a', ctx=Load()), slice=Tuple(elts=[Slice(lower=Constant(value=1), upper=Constant(value=2)), Slice(step=Constant(value=3))], ctx=Load()), ctx=Load()))\nExpression(body=Subscript(value=Name(id='a', ctx=Load()), slice=Tuple(elts=[Constant(value=1)], ctx=Load()), ctx=Load()))\nExpression(body=Subscript(value=Name(id='a', ctx=Load()), slice=Name(id='x', ctx=Load()), ctx=Load()))\nExpression(body=Call(func=Name(id='f', ctx=Load()), args=[GeneratorExp(elt=Name(id='x', ctx=Load()), generators=[comprehension(target=Name(id='x', ctx=Store()), iter=Name(id='y', ctx=Load()), is_async=0)])]))\nExpression(body=JoinedStr(values=[Constant(value='a'), FormattedValue(value=Name(id='b', ctx=Load()), conversion=114, format_spec=JoinedStr(values=[Constant(value='>'), FormattedValue(value=Name(id='w', ctx=Load()), conversion=-1)])), Constant(value='c')]))\nExpression(body=Constant(value='xy'))\nExpression(body=BoolOp(op=And(), values=[BoolOp(op=And(), values=[Name(id='a', ctx=Load()), Name(id='b', ctx=Load())]), Name(id='c', ctx=Load())]))\nExpression(body=BoolOp(op=Or(), values=[BoolOp(op=And(), values=[Name(id='a', ctx=Load()), Name(id='b', ctx=Load()), Name(id='c', ctx=Load())]), Name(id='d', ctx=Load())]))\nExpression(body=UnaryOp(op=USub(), operand=BinOp(left=Name(id='x', ctx=Load()), op=Pow(), right=Constant(value=2))))\nExpression(body=Lambda(args=arguments(), body=Constant(value=0)))\nExpression(body=Dict(keys=[None, Constant(value='b')], values=[Name(id='a', ctx=Load()), Constant(value=1)]))\nExpression(body=List(elts=[Starred(value=Name(id='a', ctx=Load()), ctx=Load()), Name(id='b', ctx=Load())], ctx=Load()))\nExpression(body=IfExp(test=Name(id='y', ctx=Load()), body=Name(id='x', ctx=Load()), orelse=Name(id='z', ctx=Load())))\nExpression(body=UnaryOp(op=Not(), operand=Compare(left=Name(id='a', ctx=Load()), ops=[In()], comparators=[Name(id='b', ctx=Load())])))\nExpression(body=Compare(left=Name(id='a', ctx=Load()), ops=[Lt(), Lt()], comparators=[Name(id='b', ctx=Load()), Name(id='c', ctx=Load())]))\nExpression(body=Constant(value='q', kind='u'))\nExpression(body=Constant(value=b'z'))\nExpression(body=JoinedStr(values=[FormattedValue(value=Name(id='x', ctx=Load()), conversion=-1), FormattedValue(value=Name(id='y', ctx=Load()), conversion=-1)]))\nExpression(body=JoinedStr(values=[Constant(value='a='), FormattedValue(value=Name(id='a', ctx=Load()), conversion=114), Constant(value=' b = '), FormattedValue(value=Name(id='b', ctx=Load()), conversion=115), Constant(value='c='), FormattedValue(value=Name(id='c', ctx=Load()), conversion=-1, format_spec=JoinedStr(values=[Constant(value='>3')])), Constant(value='d='), FormattedValue(value=Name(id='d', ctx=Load()), conversion=114, format_spec=JoinedStr(values=[Constant(value='<2')]))]))\nExpression(body=Subscript(value=Name(id='list', ctx=Load()), slice=Name(id='T', ctx=Load()), ctx=Load()))\n3 0 4 [1, 2]\n2 0 3 [1]\nModule(body=[FunctionDef(name='f', args=arguments(), body=[Pass()], type_params=[TypeVar(name='T', bound=Name(id='int', ctx=Load())), TypeVarTuple(name='Ts'), ParamSpec(name='P')]), ClassDef(name='C', body=[Pass()], type_params=[TypeVar(name='T')]), TypeAlias(name=Name(id='X', ctx=Store()), type_params=[TypeVar(name='T')], value=Subscript(value=Name(id='list', ctx=Load()), slice=Name(id='T', ctx=Load()), ctx=Load())), TypeAlias(name=Name(id='Y', ctx=Store()), value=Name(id='int', ctx=Load()))])\nModule FunctionDef x True\n['y']\nfloat True 2\n"
    );
}

#[test]
fn metaclasses_run_their_init_and_call_through_super_and_type() {
    // As mako's parsetree does: a metaclass's __init__ calls super(), and
    // its __call__ picks the class to build and hands it to type.__call__.
    let root = directory("metaclass-call");
    std::fs::write(
        root.join("main.py"),
        r##"class Meta(type):
    _classmap = {}

    def __init__(cls, clsname, bases, dict_):
        if getattr(cls, "__keyword__", None) is not None:
            cls._classmap[cls.__keyword__] = cls
        super().__init__(clsname, bases, dict_)

    def __call__(cls, keyword, *args, **kwargs):
        try:
            cls = Meta._classmap[keyword]
        except KeyError:
            pass
        return type.__call__(cls, keyword, *args, **kwargs)


class Node(object):
    pass


class Tag(Node, metaclass=Meta):
    __keyword__ = None

    def __init__(self, keyword, value=0):
        self.keyword = keyword
        self.value = value


class IncludeTag(Tag):
    __keyword__ = "include"


t = Tag("include", value=3)
print(type(t).__name__, t.keyword, t.value, sorted(Meta._classmap))
print(type(Tag("other")).__name__)
print(object.__init__(t) is None, type.__init__(Tag, "x", (), {}) is None)


class M2(type):
    def __new__(mcs, name, bases, ns):
        ns["added"] = 1
        return super().__new__(mcs, name, bases, ns)


class K(metaclass=M2):
    pass


print(K.added, type(K).__name__)
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "IncludeTag include 3 ['include']\nTag\nTrue True\n1 M2\n"
    );
}

#[test]
fn ast_places_every_node_and_reads_format_specs_as_cpython_does() {
    // Parenthesized targets, `U` prefixes, escapes and nested fields in
    // format specs, the locations of nodes made for a subscript's tuple,
    // a string's pieces and `import *`, and compile() given a tree.
    let root = directory("ast-places");
    std::fs::write(
        root.join("main.py"),
        r##"import ast
def d(s, mode='exec'):
    print(ast.dump(ast.parse(s, mode=mode), include_attributes=True))
d("(a): int = 1\n(b) = 2\n((c)): int\n(d, e) = f\n")
d("U'x'", 'eval'); d("u'x'", 'eval')
d("f'{x:\\n}'", 'eval'); d("rf'{x:\\n}'", 'eval')
d("f'{x:{y!r}}'", 'eval'); d("f'{x:{y=}}'", 'eval')
d("a[1,2]", 'eval'); d("a[1,]", 'eval'); d("a[1, 2:3]", 'eval')
d("from x import *")
print(ast.dump(ast.parse("f'ab{x}cd' 'ef'", mode="eval")))
t = ast.parse("x = 1")
print(compile(t, "<s>", "exec", ast.PyCF_ONLY_AST) is t)
for s in ['f"{x:\\{a}5}"', 'rf"{x:\\{a}5}"', 'f"{x:\\\\{a}5}"', "f\"{x:'}\"", 'f"{x:\\n\\{a}}"', "f'{x:\"}'",
          'f"""{x:a\nb}"""', 'f"""{x:\'"\'}"""', 'f"{x:\\x41\\101\\u00e9\\t}"', 'f"""{x:a\\\nb}"""', "f'{x:\\q}'"]:
    print(ast.dump(ast.parse(s, mode='eval')))
# Named escapes in a spec read as CPython reads them.
print(ast._unescaped('a\\N{BULLET}b\\N{LATIN CAPITAL LETTER A}') == 'a\u2022bA')
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "Module(body=[AnnAssign(target=Name(id='a', ctx=Store(), lineno=1, col_offset=1, end_lineno=1, end_col_offset=2), annotation=Name(id='int', ctx=Load(), lineno=1, col_offset=5, end_lineno=1, end_col_offset=8), value=Constant(value=1, lineno=1, col_offset=11, end_lineno=1, end_col_offset=12), simple=0, lineno=1, col_offset=0, end_lineno=1, end_col_offset=12), Assign(targets=[Name(id='b', ctx=Store(), lineno=2, col_offset=1, end_lineno=2, end_col_offset=2)], value=Constant(value=2, lineno=2, col_offset=6, end_lineno=2, end_col_offset=7), lineno=2, col_offset=0, end_lineno=2, end_col_offset=7), AnnAssign(target=Name(id='c', ctx=Store(), lineno=3, col_offset=2, end_lineno=3, end_col_offset=3), annotation=Name(id='int', ctx=Load(), lineno=3, col_offset=7, end_lineno=3, end_col_offset=10), simple=0, lineno=3, col_offset=0, end_lineno=3, end_col_offset=10), Assign(targets=[Tuple(elts=[Name(id='d', ctx=Store(), lineno=4, col_offset=1, end_lineno=4, end_col_offset=2), Name(id='e', ctx=Store(), lineno=4, col_offset=4, end_lineno=4, end_col_offset=5)], ctx=Store(), lineno=4, col_offset=0, end_lineno=4, end_col_offset=6)], value=Name(id='f', ctx=Load(), lineno=4, col_offset=9, end_lineno=4, end_col_offset=10), lineno=4, col_offset=0, end_lineno=4, end_col_offset=10)])\nExpression(body=Constant(value='x', lineno=1, col_offset=0, end_lineno=1, end_col_offset=4))\nExpression(body=Constant(value='x', kind='u', lineno=1, col_offset=0, end_lineno=1, end_col_offset=4))\nExpression(body=JoinedStr(values=[FormattedValue(value=Name(id='x', ctx=Load(), lineno=1, col_offset=3, end_lineno=1, end_col_offset=4), conversion=-1, format_spec=JoinedStr(values=[Constant(value='\\n', lineno=1, col_offset=5, end_lineno=1, end_col_offset=7)], lineno=1, col_offset=4, end_lineno=1, end_col_offset=7), lineno=1, col_offset=2, end_lineno=1, end_col_offset=8)], lineno=1, col_offset=0, end_lineno=1, end_col_offset=9))\nExpression(body=JoinedStr(values=[FormattedValue(value=Name(id='x', ctx=Load(), lineno=1, col_offset=4, end_lineno=1, end_col_offset=5), conversion=-1, format_spec=JoinedStr(values=[Constant(value='\\\\n', lineno=1, col_offset=6, end_lineno=1, end_col_offset=8)], lineno=1, col_offset=5, end_lineno=1, end_col_offset=8), lineno=1, col_offset=3, end_lineno=1, end_col_offset=9)], lineno=1, col_offset=0, end_lineno=1, end_col_offset=10))\nExpression(body=JoinedStr(values=[FormattedValue(value=Name(id='x', ctx=Load(), lineno=1, col_offset=3, end_lineno=1, end_col_offset=4), conversion=-1, format_spec=JoinedStr(values=[FormattedValue(value=Name(id='y', ctx=Load(), lineno=1, col_offset=6, end_lineno=1, end_col_offset=7), conversion=114, lineno=1, col_offset=5, end_lineno=1, end_col_offset=10)], lineno=1, col_offset=4, end_lineno=1, end_col_offset=10), lineno=1, col_offset=2, end_lineno=1, end_col_offset=11)], lineno=1, col_offset=0, end_lineno=1, end_col_offset=12))\nExpression(body=JoinedStr(values=[FormattedValue(value=Name(id='x', ctx=Load(), lineno=1, col_offset=3, end_lineno=1, end_col_offset=4), conversion=-1, format_spec=JoinedStr(values=[Constant(value='y=', lineno=1, col_offset=6, end_lineno=1, end_col_offset=8), FormattedValue(value=Name(id='y', ctx=Load(), lineno=1, col_offset=6, end_lineno=1, end_col_offset=7), conversion=114, lineno=1, col_offset=5, end_lineno=1, end_col_offset=9)], lineno=1, col_offset=4, end_lineno=1, end_col_offset=9), lineno=1, col_offset=2, end_lineno=1, end_col_offset=10)], lineno=1, col_offset=0, end_lineno=1, end_col_offset=11))\nExpression(body=Subscript(value=Name(id='a', ctx=Load(), lineno=1, col_offset=0, end_lineno=1, end_col_offset=1), slice=Tuple(elts=[Constant(value=1, lineno=1, col_offset=2, end_lineno=1, end_col_offset=3), Constant(value=2, lineno=1, col_offset=4, end_lineno=1, end_col_offset=5)], ctx=Load(), lineno=1, col_offset=2, end_lineno=1, end_col_offset=5), ctx=Load(), lineno=1, col_offset=0, end_lineno=1, end_col_offset=6))\nExpression(body=Subscript(value=Name(id='a', ctx=Load(), lineno=1, col_offset=0, end_lineno=1, end_col_offset=1), slice=Tuple(elts=[Constant(value=1, lineno=1, col_offset=2, end_lineno=1, end_col_offset=3)], ctx=Load(), lineno=1, col_offset=2, end_lineno=1, end_col_offset=4), ctx=Load(), lineno=1, col_offset=0, end_lineno=1, end_col_offset=5))\nExpression(body=Subscript(value=Name(id='a', ctx=Load(), lineno=1, col_offset=0, end_lineno=1, end_col_offset=1), slice=Tuple(elts=[Constant(value=1, lineno=1, col_offset=2, end_lineno=1, end_col_offset=3), Slice(lower=Constant(value=2, lineno=1, col_offset=5, end_lineno=1, end_col_offset=6), upper=Constant(value=3, lineno=1, col_offset=7, end_lineno=1, end_col_offset=8), lineno=1, col_offset=5, end_lineno=1, end_col_offset=8)], ctx=Load(), lineno=1, col_offset=2, end_lineno=1, end_col_offset=8), ctx=Load(), lineno=1, col_offset=0, end_lineno=1, end_col_offset=9))\nModule(body=[ImportFrom(module='x', names=[alias(name='*', lineno=1, col_offset=14, end_lineno=1, end_col_offset=15)], level=0, lineno=1, col_offset=0, end_lineno=1, end_col_offset=15)])\nExpression(body=JoinedStr(values=[Constant(value='ab'), FormattedValue(value=Name(id='x', ctx=Load()), conversion=-1), Constant(value='cdef')]))\nTrue\nExpression(body=JoinedStr(values=[FormattedValue(value=Name(id='x', ctx=Load()), conversion=-1, format_spec=JoinedStr(values=[Constant(value='\\\\'), FormattedValue(value=Name(id='a', ctx=Load()), conversion=-1), Constant(value='5')]))]))\nExpression(body=JoinedStr(values=[FormattedValue(value=Name(id='x', ctx=Load()), conversion=-1, format_spec=JoinedStr(values=[Constant(value='\\\\'), FormattedValue(value=Name(id='a', ctx=Load()), conversion=-1), Constant(value='5')]))]))\nExpression(body=JoinedStr(values=[FormattedValue(value=Name(id='x', ctx=Load()), conversion=-1, format_spec=JoinedStr(values=[Constant(value='\\\\'), FormattedValue(value=Name(id='a', ctx=Load()), conversion=-1), Constant(value='5')]))]))\nExpression(body=JoinedStr(values=[FormattedValue(value=Name(id='x', ctx=Load()), conversion=-1, format_spec=JoinedStr(values=[Constant(value=\"'\")]))]))\nExpression(body=JoinedStr(values=[FormattedValue(value=Name(id='x', ctx=Load()), conversion=-1, format_spec=JoinedStr(values=[Constant(value='\\n\\\\'), FormattedValue(value=Name(id='a', ctx=Load()), conversion=-1)]))]))\nExpression(body=JoinedStr(values=[FormattedValue(value=Name(id='x', ctx=Load()), conversion=-1, format_spec=JoinedStr(values=[Constant(value='\"')]))]))\nExpression(body=JoinedStr(values=[FormattedValue(value=Name(id='x', ctx=Load()), conversion=-1, format_spec=JoinedStr(values=[Constant(value='a\\nb')]))]))\nExpression(body=JoinedStr(values=[FormattedValue(value=Name(id='x', ctx=Load()), conversion=-1, format_spec=JoinedStr(values=[Constant(value='\\'\"\\'')]))]))\nExpression(body=JoinedStr(values=[FormattedValue(value=Name(id='x', ctx=Load()), conversion=-1, format_spec=JoinedStr(values=[Constant(value='AAé\\t')]))]))\nExpression(body=JoinedStr(values=[FormattedValue(value=Name(id='x', ctx=Load()), conversion=-1, format_spec=JoinedStr(values=[Constant(value='ab')]))]))\nExpression(body=JoinedStr(values=[FormattedValue(value=Name(id='x', ctx=Load()), conversion=-1, format_spec=JoinedStr(values=[Constant(value='\\\\q')]))]))\nTrue\n"
    );
}

#[test]
fn keyword_arguments_spread_from_any_mapping() {
    // As mako's SetLikeDict(**parent.topleveldefs) does: ** takes a dict
    // subclass's entries, or a mapping's keys() and indexing, as CPython
    // does.
    let root = directory("mapping-spread");
    std::fs::write(
        root.join("main.py"),
        r##"class SetLikeDict(dict):
    def union(self, other):
        x = SetLikeDict(**self)
        x.update(other)
        return x

def f(**kw):
    return sorted(kw.items())

d = SetLikeDict(a=1, b=2)
print(f(**d), type(SetLikeDict(**d)).__name__, sorted(d.union({'c': 3}).items()))

class M:
    def keys(self):
        return ['x', 'y']
    def __getitem__(self, k):
        return k * 2
print(f(**M()))

class Iterated(dict):
    def __iter__(self):
        return iter(['p'])
    def keys(self):
        return ['p']
    def __getitem__(self, k):
        return 'from-getitem'
print(f(**Iterated(p=1, q=2)))

class KeysOnly(dict):
    def keys(self):
        return ['zz']
print(f(**KeysOnly(a=1)))

from collections import OrderedDict
print(f(**OrderedDict(m=1)))
try:
    f(**3)
except TypeError:
    print("TypeError int")
try:
    f(**{1: 2})
except TypeError:
    print("TypeError key")
try:
    f(**M(), x=1)
except TypeError:
    print("TypeError duplicate")

class IterOnly(dict):
    def __iter__(self):
        return iter(['a'])
print(f(**IterOnly(a=1, b=2)))

class StaticIter(dict):
    @staticmethod
    def __iter__():
        return iter([])
    def keys(self):
        return ['k']
    def __getitem__(self, k):
        return 'ks'
print(f(**StaticIter(z=1)))

class NoneIter(dict):
    __iter__ = None
    def keys(self):
        return ['n']
    def __getitem__(self, k):
        return 'ns'
print(f(**NoneIter(z=1)))

class Prop:
    @property
    def keys(self):
        return lambda: ['p']
    def __getitem__(self, k):
        return 'pv'
print(f(**Prop()))

class Inst:
    def __init__(self):
        self.keys = lambda: ['i']
    def __getitem__(self, k):
        return 'iv'
print(f(**Inst()))

class Base:
    def keys(self):
        return ['b']
    def __getitem__(self, k):
        return 'bv'
class Derived(Base):
    pass
print(f(**Derived()))
try:
    f(**object())
except TypeError:
    print("TypeError object")
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "[('a', 1), ('b', 2)] SetLikeDict [('a', 1), ('b', 2), ('c', 3)]\n[('x', 'xx'), ('y', 'yy')]\n[('p', 'from-getitem')]\n[('a', 1)]\n[('m', 1)]\nTypeError int\nTypeError key\nTypeError duplicate\n[('a', 1), ('b', 2)]\n[('k', 'ks')]\n[('n', 'ns')]\n[('p', 'pv')]\n[('i', 'iv')]\n[('b', 'bv')]\nTypeError object\n"
    );
}

#[test]
fn the_collector_frees_cycles_while_the_program_runs() {
    let root = directory("collector");
    std::fs::write(
        root.join("main.py"),
        r#"
import gc

class Node:
    def __init__(self, outer):
        self.outer = outer
        self.children = []
        if outer is not None:
            outer.children.append(self)

def tree():
    root = Node(None)
    for _ in range(3):
        Node(root)

gc.disable()
for _ in range(10):
    tree()
print(gc.isenabled(), gc.collect() >= 40)

gc.set_threshold(-1)
print(gc.get_threshold()[0])
gc.set_threshold(0)
print(gc.get_threshold()[0])
for big in (2**31, -2**31 - 1, 2**64, -2**64):
    try:
        gc.set_threshold(big)
    except OverflowError as e:
        print("OverflowError", e)

gc.enable()
gc.set_threshold(50)
print(gc.isenabled(), gc.get_threshold()[0])
for _ in range(1000):
    tree()
print(gc.get_count()[0] < 50)

# Collecting on every value made, while a list is sorted by a key the
# program computes and values are reached only through sets and cycles
# that are still in use.
gc.set_threshold(1)
kept = Node(None)
Node(kept)
held = {kept}
items = [Node(None) for _ in range(20)]
for n, item in enumerate(items):
    item.n = n
    item.self = item
def key(item):
    tree()
    return -item.n
items.sort(key=key)
print([item.n for item in items[:3]], len(kept.children), kept.children[0].outer is kept)
print(next(iter(held)) is kept, sorted(n.n for n in items) == list(range(20)))
"#,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "False True\n-1\n0\nOverflowError signed integer is greater than maximum\nOverflowError signed integer is less than minimum\nOverflowError Python int too large to convert to C long\nOverflowError Python int too large to convert to C long\nTrue 50\nTrue\n[19, 18, 17] 1 True\nTrue True\n"
    );
}

#[test]
fn a_file_open_to_update_is_written_piece_by_piece_at_its_end() {
    let root = directory("update-append");
    std::fs::write(root.join("had.txt"), "one\n").unwrap();
    std::fs::write(
        root.join("main.py"),
        r#"
with open("out.txt", "w+", encoding="utf-8") as f:
    for n in range(2000):
        f.write("0x{:02x},".format(n % 256))
        if n % 16 == 15:
            f.write("\n")
    print(f.tell())
    f.write("é\n")
    print(f.tell(), repr(f.read()))
    f.seek(0)
    print(repr(f.read(10)))
    f.seek(0, 2)
    f.write("end\r\n")
    f.write("last")
text = open("out.txt", encoding="utf-8", newline="").read()
print(len(text), repr(text[:12]), repr(text[-14:]))

with open("had.txt", "r+") as f:
    print(repr(f.read()))
    f.write("two\n")
    f.write("three\n")
    f.seek(0)
    print(repr(f.read()))
print(repr(open("had.txt").read()))

with open("bin.dat", "w+b") as f:
    for n in range(300):
        f.write(bytes([n % 256]))
    print(f.tell())
    f.seek(250)
    print(f.read())
    f.write(b"\xff\x00")
print(len(open("bin.dat", "rb").read()), open("bin.dat", "rb").read()[-3:])

# Another handle adds to the file between this one's writes: each write
# still goes where this handle's last one ended.
with open("two.dat", "w+b") as f:
    f.write(b"abc")
    f.flush()
    with open("two.dat", "ab") as g:
        g.write(b"d")
    f.write(b"X")
    f.flush()
    print(open("two.dat", "rb").read())
    f.write(b"YZ")
    f.seek(0)
    print(f.read())
print(open("two.dat", "rb").read())

with open("two.txt", "w+", encoding="utf-8") as f:
    f.write("A")
    f.flush()
    with open("two.txt", "a") as g:
        g.write("B")
    f.write("C")
    f.flush()
    print(repr(open("two.txt").read()), f.tell())

with open("made.txt", "x+") as f:
    f.write("one\n")
    f.write("two\n")
    print(f.tell())
    f.seek(0)
    print(repr(f.read()))
    f.write("three\n")
print(repr(open("made.txt").read()))

# After a change of encoding the place told is still the file's size.
with open("enc.txt", "w+", encoding="latin-1") as f:
    f.write("\u00e9")
    f.reconfigure(encoding="utf-8")
    f.write("x")
    f.flush()
    print(f.tell() == len(open("enc.txt", "rb").read()))
"#,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "10125\n10128 ''\n'0x00,0x01,'\n10136 '0x00,0x01,0x' 'f,\\né\\nend\\r\\nlast'\n'one\\n'\n'one\\ntwo\\nthree\\n'\n'one\\ntwo\\nthree\\n'\n300\nb'\\xfa\\xfb\\xfc\\xfd\\xfe\\xff\\x00\\x01\\x02\\x03\\x04\\x05\\x06\\x07\\x08\\t\\n\\x0b\\x0c\\r\\x0e\\x0f\\x10\\x11\\x12\\x13\\x14\\x15\\x16\\x17\\x18\\x19\\x1a\\x1b\\x1c\\x1d\\x1e\\x1f !\"#$%&\\'()*+'\n302 b'+\\xff\\x00'\nb'abcX'\nb'abcXYZ'\nb'abcXYZ'\n'AC' 2\n8\n'one\\ntwo\\n'\n'one\\ntwo\\nthree\\n'\nTrue\n"
    );
}

#[test]
fn a_first_write_at_the_end_keeps_what_another_handle_added() {
    let root = directory("update-first-write");
    std::fs::write(
        root.join("main.py"),
        r#"
with open("data.bin", "wb") as f:
    f.write(b"abc")
f = open("data.bin", "r+b")
f.seek(0, 2)
with open("data.bin", "ab") as g:
    g.write(b"def")
f.write(b"")
f.flush()
print(open("data.bin", "rb").read())
f.write(b"X")
f.close()
print(open("data.bin", "rb").read())

with open("data.txt", "w") as f:
    f.write("abc")
f = open("data.txt", "r+")
f.seek(0, 2)
with open("data.txt", "a") as g:
    g.write("def")
f.write("")
f.flush()
print(repr(open("data.txt").read()))
f.write("X")
f.close()
print(repr(open("data.txt").read()))
"#,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(run.stdout, "b'abcdef'\nb'abcXef'\n'abcdef'\n'abcXef'\n");
}

/// A class keeps where its members are found, and what it keeps gives way
/// when a name is added to or removed from a class it is searched
/// through: the output is CPython's.
#[test]
fn a_class_finds_its_members_as_they_are_now() {
    let root = std::env::temp_dir().join(format!("uast-python-resolution-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(
        root.join("main.py"),
        r#"class A:
    def who(self):
        return "A"
    kind = "a"

class B(A):
    pass

class C(A):
    def who(self):
        return "C"

class D(B, C):
    pass

d = D()
print(d.who(), d.kind, isinstance(d, A), isinstance(d, C), issubclass(D, B))
print(hasattr(d, "extra"), getattr(d, "extra", None))

# A name added to a class in between is found before the one kept.
B.who = lambda self: "B"
print(d.who())
# One added to a class after it is not.
A.extra = 1
print(d.extra, hasattr(d, "extra"))
C.extra = 2
print(d.extra)
# One removed gives way to the next again.
del B.who
print(d.who())
del C.who
print(d.who())
del C.extra
print(d.extra)
del A.extra
print(hasattr(d, "extra"))
# A value set under a name already there is read where it was.
A.kind = "aa"
print(d.kind)
D.kind = "d"
print(d.kind, B().kind)
setattr(C, "kind", "c")
print(d.kind, D.__mro__[2].kind, B().kind)

# A class made later reads its own bases.
class E(D):
    kind = "e"
e = E()
print(e.kind, e.who(), isinstance(e, B), isinstance(d, E))

# A property of a base found through two others.
class Named:
    def __init__(self, name):
        self._name = name
    @property
    def name(self):
        return self._name

class Tagged:
    tag = "t"

class Both(Named, Tagged):
    pass

b = Both("x")
print(b.name, b.tag)
Tagged.name = "shadowed?"
print(b.name)
Named.tag = "n"
print(b.tag)
"#,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "C a True True True\nFalse None\nB\n1 True\n2\nC\nA\n1\nFalse\naa\nd aa\nd c aa\ne A True False\nx t\nx\nn\n"
    );
}

/// A loop's turns share a scope only when nothing made in a turn kept
/// it: functions made in a loop see what CPython's see.
#[test]
fn each_turn_of_a_loop_keeps_what_was_made_in_it() {
    let root = std::env::temp_dir().join(format!("uast-python-turns-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(
        root.join("main.py"),
        r#"# The turns of a loop: what a turn made keeps what it saw.
made = []
for n in range(3):
    def f(n=n):
        return n
    made.append(f)
    made.append(lambda: n)
print([f() for f in made])

def loops():
    out = []
    for a in range(3):
        k = a * 2
        out.append(lambda: (a, k))
    total = 0
    i = 0
    while i < 4:
        j = i
        total += j
        i += 1
    return [f() for f in out], total, j

print(loops())

def gen():
    for x in range(3):
        y = x + 1
        yield lambda: (x, y)

print([g() for g in list(gen())])
"#,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "[0, 2, 1, 2, 2, 2]\n([(2, 4), (2, 4), (2, 4)], 6, 3)\n[(2, 3), (2, 3), (2, 3)]\n"
    );
}

/// A program whose input is a pipe runs once, when it is given its input,
/// in the directory and with the variables there were when it was made;
/// output that does not decode does not run it again.
#[test]
fn a_popen_with_piped_input_runs_once_where_it_was_made() {
    let root = directory("popen-input");
    std::fs::create_dir_all(root.join("tools")).unwrap();
    std::fs::write(
        root.join("tools/helper"),
        "#!/bin/sh\necho \"$(pwd) $GREETING $(cat)\"\n",
    )
    .unwrap();
    std::fs::set_permissions(
        root.join("tools/helper"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    std::fs::write(
        root.join("main.py"),
        r#"
import os, subprocess
os.environ["GREETING"] = "hello"
os.chdir("tools")
p = subprocess.Popen(["./helper"], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
os.chdir("..")
del os.environ["GREETING"]
out, _ = p.communicate(b"data")
print(out.decode().strip() == os.path.realpath("tools") + " hello data")
# Its output does not decode: it ran all the same, and runs no more.
p = subprocess.Popen(["sh", "-c", "echo x >> count; printf '\\377'"],
                     stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
try:
    p.communicate("")
except UnicodeDecodeError:
    print("undecodable")
print(p.wait(), p.returncode, open("count").read().count("x"))
# Text written to its input is counted in characters, and encoded as asked.
p = subprocess.Popen(["cat"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, encoding="latin-1")
print(p.stdin.write("café"))
p.stdin.close()
print(repr(p.stdout.read()))
p = subprocess.Popen(["od", "-An", "-tx1"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, encoding="latin-1")
print(p.communicate("é")[0].split())
# Text written in pieces is one stream, with one byte-order mark;
# what communicate gives is encoded on its own, as CPython does.
p = subprocess.Popen(["od", "-An", "-tx1"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, encoding="utf-8-sig")
p.stdin.write("a")
p.stdin.write("b")
print(p.communicate("c")[0].split())
# Nothing written is nothing, with no mark.
p = subprocess.Popen(["od", "-An", "-tx1"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, encoding="utf-8-sig")
print(p.communicate("")[0].split())
# But a first write of nothing gives utf-8-sig's mark (and nothing for
# utf-16), as in CPython.
for encoding in ["utf-8-sig", "utf-16"]:
    p = subprocess.Popen(["od", "-An", "-tx1"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, encoding=encoding, errors="replace")
    p.stdin.write("")
    p.stdin.close()
    print(len(p.stdout.read().split()))
# What cannot be encoded fails where it is written.
p = subprocess.Popen(["cat"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, encoding="ascii")
try:
    p.stdin.write("\u00e9")
except UnicodeEncodeError:
    print("unencodable")
p.stdin.write("ok")
print(p.communicate()[0])
"#,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    )
    .unwrap();
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "True\nundecodable\n0 0 1\n4\n'caf\u{e9}'\n['e9']\n['ef', 'bb', 'bf', '61', '62', 'ef', 'bb', 'bf', '63']\n[]\n3\n0\nunencodable\nok\n"
    );
}

/// An index object's `__index__` runs while the index is converted, so it
/// may change the sequence being indexed. The position is checked against
/// the length the sequence has afterwards, as CPython does, rather than
/// against one read before the callback ran.
#[test]
fn an_index_that_shrinks_its_list_is_checked_against_the_new_length() {
    let root = directory("index-shrinks-list");
    std::fs::write(
        root.join("main.py"),
        r##"items = [10]


class Shrink:
    def __index__(self):
        items.clear()
        return 0


for op in ('read', 'slice', 'set', 'del'):
    items = [10]
    try:
        if op == 'read':
            print('read', items[Shrink()])
        elif op == 'slice':
            print('slice', items[Shrink():])
        elif op == 'set':
            items[Shrink()] = 5
            print('set', items)
        else:
            del items[Shrink()]
            print('del', items)
    except Exception as e:
        print(op, type(e).__name__, e)
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r##"read IndexError list index out of range
slice []
set IndexError list assignment index out of range
del IndexError list assignment index out of range
"##
    );
}

/// A typed enum's member takes the value its member type makes of the
/// declaration: `A = '2'` in an `IntEnum` has the value 2, is what
/// `Code(2)` finds, and is what another member declared as `2` aliases.
#[test]
fn a_typed_enum_members_value_is_the_converted_one() {
    let root = directory("enum-converted-value");
    std::fs::write(
        root.join("main.py"),
        r##"import enum


class Code(enum.IntEnum):
    A = '2'


print(repr(Code.A.value), type(Code.A.value).__name__)
print(Code(2) is Code.A)
print(str(Code.A), format(Code.A))


class Aliased(enum.IntEnum):
    A = '2'
    B = 2


print(Aliased.B is Aliased.A, list(Aliased))


class Plain(enum.Enum):
    A = '2'


print(repr(Plain.A.value))
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r##"2 int
True
2 2
True [<Aliased.A: 2>]
'2'
"##
    );
}

/// A step that is an object giving 1 through `__index__` steps by one, as
/// `1` does: the assignment splices, so the replacement need not be the
/// same length as the range it covers.
#[test]
fn a_unit_step_given_by_index_object_splices() {
    let root = directory("index-unit-step");
    std::fs::write(
        root.join("main.py"),
        r##"import enum


class Step(enum.IntEnum):
    ONE = 1


xs = [1, 2]
xs[::Step.ONE] = [9]
print(xs)
xs[::Step.ONE] = [4, 5, 6]
print(xs)
del xs[::Step.ONE]
print(xs)
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(run.stdout, "[9]\n[4, 5, 6]\n[]\n");
}

/// `__index__` is a special method, bound as Python binds one: a plain
/// method takes the instance, a `@classmethod` the class, a
/// `@property` is read.
#[test]
fn an_index_member_is_bound_as_a_special_method_is() {
    let root = directory("index-bound-member");
    std::fs::write(
        root.join("main.py"),
        r##"class FromClass:
    @classmethod
    def __index__(cls):
        return 0


class FromProperty:
    @property
    def __index__(self):
        return 1


class FromMethod:
    def __index__(self):
        return -1


lst = [7, 8]
try:
    lst[FromProperty()]
except TypeError as e:
    print('property', e)
print(lst[FromClass()], lst[FromMethod()])
print('abc'[FromClass()], (1, 2)[FromMethod()])
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "property 'int' object is not callable\n7 8\na 2\n"
    );
}

#[test]
fn a_list_subclass_slice_converts_each_bound_once() {
    let root = directory("list-subclass-slice-once");
    std::fs::write(
        root.join("main.py"),
        r##"class Sub(list):
    pass


items = Sub([10, 20, 30])
calls = []


class Start:
    def __index__(self):
        calls.append('start')
        items.pop()
        return 0


print(items[Start():], list(items), calls)
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(run.stdout, "[10, 20] [10, 20] ['start']\n");
}

#[test]
fn a_custom_container_receives_raw_slice_bounds() {
    let root = directory("custom-raw-slice");
    std::fs::write(
        root.join("main.py"),
        r##"class Custom:
    def __getitem__(self, key):
        return (key.start, key.stop, key.step)


c = Custom()
print(c['first':'last'], c[::0])
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(run.stdout, "('first', 'last', None) (None, None, 0)\n");
}

#[test]
fn slice_writes_and_deletes_convert_step_before_start_and_stop() {
    let root = directory("slice-step-before-bounds");
    std::fs::write(
        root.join("main.py"),
        r##"def run_case(kind):
    log = []
    begin = 0

    class Start:
        def __index__(self):
            log.append(('start', begin))
            return begin

    class Step:
        def __index__(self):
            nonlocal begin
            log.append(('step', begin))
            begin = 1
            return 1

    def gen():
        log.append(('rhs', begin))
        yield 99

    xs = [10, 20, 30]
    if kind == 'del_slice':
        del xs[slice(Start(), 2, Step())]
    elif kind == 'del_colon':
        del xs[Start():2:Step()]
    elif kind == 'set_slice':
        xs[slice(Start(), 2, Step())] = gen()
    elif kind == 'set_colon':
        xs[Start():2:Step()] = gen()
    print(kind, xs, log)


for k in ('del_slice', 'del_colon', 'set_slice', 'set_colon'):
    run_case(k)
"##,
    )
    .unwrap();
    let run = ScriptRun::of(
        &root.join("main.py").to_string_lossy(),
        &[],
        &root.to_string_lossy(),
    );
    let _ = std::fs::remove_dir_all(&root);
    let run = run.unwrap();
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "del_slice [10, 30] [('step', 0), ('start', 1)]\n\
         del_colon [10, 30] [('step', 0), ('start', 1)]\n\
         set_slice [10, 99, 30] [('step', 0), ('start', 1), ('rhs', 1)]\n\
         set_colon [10, 99, 30] [('step', 0), ('start', 1), ('rhs', 1)]\n"
    );
}
