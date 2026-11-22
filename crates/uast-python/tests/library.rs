//! Python programs run end to end: lowering, the evaluator and the library.

mod common;
use common::{Memory, run, run_in, run_with};

#[test]
fn prints_and_arithmetic() {
    assert_eq!(
        run("print(1 + 2, 7 // 2, 7 % 3, -7 % 3, 2 ** 10, 7 / 2)\n"),
        "3 3 1 2 1024 3.5\n"
    );
}

#[test]
fn strings_and_their_methods() {
    let out = run(r#"
s = "  Hello, World  "
print(s.strip().lower().replace("world", "there"))
print(",".join(["a", "b", "c"]), "a b  c".split(), "a,b,,c".split(","))
print("x=%d y=%s z=%.2f" % (3, "q", 1.5))
print("{} and {name}".format(1, name="two"), f"{3 * 4:>5}|")
print("abc".startswith(("x", "a")), "file.tar.gz".rsplit(".", 1), "ab".center(6, "*"))
"#);
    assert_eq!(
        out,
        "hello, there\na,b,c ['a', 'b', 'c'] ['a', 'b', '', 'c']\nx=3 y=q z=1.50\n1 and two    12|\nTrue ['file.tar', 'gz'] **ab**\n"
    );
}

#[test]
fn lists_dicts_and_sets() {
    let out = run(r#"
xs = [3, 1, 2]
xs.append(5)
xs.sort(reverse=True)
d = {"b": 2, "a": 1}
d.setdefault("c", 3)
s = {1, 2, 3} | {3, 4}
print(xs, sorted(d.items()), d.get("z", 0), sorted(s), 4 in s, len(s - {1}))
print([x * x for x in range(5) if x % 2], {k: v for k, v in zip("ab", [1, 2])})
"#);
    assert_eq!(
        out,
        "[5, 3, 2, 1] [('a', 1), ('b', 2), ('c', 3)] 0 [1, 2, 3, 4] True 3\n[1, 9] {'a': 1, 'b': 2}\n"
    );
}

#[test]
fn classes_exceptions_and_with() {
    let out = run(r#"
class Base:
    def __init__(self, n):
        self.n = n
    def show(self):
        return "Base(%d)" % self.n

class Child(Base):
    def __init__(self, n):
        super().__init__(n * 2)

class Oops(ValueError):
    pass

try:
    raise Oops("bad")
except ValueError as e:
    print("caught", e, isinstance(e, Oops))
finally:
    print("done")
print(Child(3).show())
"#);
    assert_eq!(out, "caught bad True\ndone\nBase(6)\n");
}

#[test]
fn files_through_the_environment() {
    let out = run_with(
        r#"
import os
with open("/work/data.txt") as f:
    lines = [l.rstrip() for l in f]
with open("/work/out.txt", "w") as f:
    f.write("|".join(lines))
print(lines, open("/work/out.txt").read(), os.path.exists("/work/out.txt"))
"#,
        &[("/work/data.txt", "one\ntwo\n")],
        &[],
    )
    .unwrap();
    assert_eq!(out, "['one', 'two'] one|two True\n");
}

#[test]
fn sys_and_os_path() {
    let out = run_with(
        r#"
import sys, os.path
print(sys.argv[1:], os.path.join("a", "b/c.txt"), os.path.splitext("x/y.tar.gz"))
print(os.path.normpath("a/./b/../c"), os.path.relpath("/work/x/y", "/work"), os.path.basename("/p/q"))
print(os.cpu_count(), os.environ["HOME"], sys.version_info[0] >= 3)
"#,
        &[],
        &["--jobs", "4"],
    )
    .unwrap();
    assert_eq!(
        out,
        "['--jobs', '4'] a/b/c.txt ('x/y.tar', '.gz')\na/c x/y q\n8 /home/test True\n"
    );
}

#[test]
fn regular_expressions() {
    let out = run(r#"
import re
m = re.match(r"(\w+)-(?P<num>\d+)", "item-42 rest")
print(m.group(1), m.group("num"), m.span(), m.groups())
print(re.findall(r"\d+", "a1b22c333"), re.sub(r"(\d)", r"<\1>", "a1b2"))
print(re.split(r"[,;]\s*", "x, y;z"), re.search("z$", "xyz") is not None, re.fullmatch("a+", "aab"))
pat = re.compile("ab", re.I)
print(pat.search("xxAB").start(), re.escape("a.b"))
"#);
    assert_eq!(
        out,
        "item 42 (0, 7) ('item', '42')\n['1', '22', '333'] a<1>b<2>\n['x', 'y', 'z'] True None\n2 a\\.b\n"
    );
}

#[test]
fn imports_a_module_beside_it() {
    let out = run_with(
        "import helper\nfrom helper import twice\nprint(helper.NAME, twice(21))\n",
        &[(
            "/work/helper.py",
            "NAME = 'helper'\ndef twice(x):\n    return x * 2\n",
        )],
        &[],
    )
    .unwrap();
    assert_eq!(out, "helper 42\n");
}

#[test]
fn uncaught_exceptions_are_reported() {
    let err = run_with("d = {}\nd['missing']\n", &[], &[]).unwrap_err();
    assert!(err.starts_with("KeyError"), "{err}");
}

#[test]
fn argparse_reads_options_and_positionals() {
    let out = run_with(
        r#"
import argparse
parser = argparse.ArgumentParser()
parser.add_argument("--mem_per_link_gb", type=int, default=8)
parser.add_argument("--reserve_mem_gb", type=int, default=0)
parser.add_argument("-v", "--verbose", action="store_true")
parser.add_argument("-I", dest="includes", action="append", default=[])
parser.add_argument("files", nargs="*")
args = parser.parse_args()
print(args.mem_per_link_gb, args.reserve_mem_gb, args.verbose, args.includes, args.files)
"#,
        &[],
        &[
            "--mem_per_link_gb=16",
            "-v",
            "a.cc",
            "-I",
            "x",
            "-Iy",
            "b.cc",
        ],
    )
    .unwrap();
    assert_eq!(out, "16 0 True ['x', 'y'] ['a.cc', 'b.cc']\n");
}

#[test]
fn argparse_reads_sys_argv_as_the_script_set_it() {
    let out = run_with(
        r#"
import argparse, sys
sys.argv = ["tool.py", "--n", "3"]
p = argparse.ArgumentParser()
p.add_argument("--n", type=int)
print(p.prog, p.parse_args().n)
"#,
        &[],
        &["--n", "1"],
    )
    .unwrap();
    assert_eq!(out, "tool.py 3\n");
}

#[test]
fn argparse_reports_bad_arguments() {
    let err = run_with(
        "import argparse\np = argparse.ArgumentParser(prog='tool')\np.add_argument('--n', type=int)\np.parse_args(['--n', 'x'])\n",
        &[],
        &[],
    )
    .unwrap_err();
    assert!(err.starts_with("SystemExit"), "{err}");
}

/// A program whose input is a pipe runs when it is given its input, as
/// py_vulcanize gives rcssmin a stylesheet.
#[test]
fn a_popen_with_piped_input_gets_what_communicate_gives() {
    let out = run(r#"
import subprocess
p = subprocess.Popen(["cat"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
print(p.returncode)
print(p.communicate(input="caf\u00e9".encode("utf-8")), p.wait(), p.returncode)
p = subprocess.Popen(["cat"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
print(p.communicate("one\n"))
p = subprocess.Popen(["cat"], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
p.stdin.write(b"two ")
p.stdin.write(b"three")
p.stdin.close()
print(p.stdout.read(), p.wait())
p = subprocess.Popen(["cat"], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
p.stdin.write(b"four ")
print(p.communicate(b"five"))
p = subprocess.Popen(["cat"], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
print(p.wait(), p.stdout.read())
"#);
    assert_eq!(
        out,
        "None\n(b'caf\\xc3\\xa9', b'') 0 0\n('one\\n', None)\n\
         b'two three' 0\n(b'four five', None)\n0 b''\n"
    );
}

#[test]
fn subprocess_runs_through_the_environment() {
    let out = run(r#"
import subprocess
print(repr(subprocess.check_output(["echo", "hi", "there"])))
r = subprocess.run(["false"])
print(r.returncode)
try:
    subprocess.check_call(["false"])
except subprocess.CalledProcessError as e:
    print("failed", e.returncode)
p = subprocess.Popen(["echo", "x"], stdout=subprocess.PIPE)
out, _ = p.communicate()
print(out.strip(), p.returncode)
print(repr(subprocess.check_output(["echo", "a"], text=True)), subprocess.run(["echo", "b"], capture_output=True).stdout.decode())
"#);
    assert_eq!(out, "b'hi there\\n'\n1\nfailed 1\nb'x' 0\n'a\\n' b\n\n");
}

#[test]
fn datetime_and_calendar_compute_a_build_date() {
    // The date arithmetic of Chromium's compute_build_timestamp.py.
    let out = run(r#"
import calendar, datetime

def first_sunday(year, month):
    weeks = calendar.Calendar().monthdays2calendar(year, month)
    return [d[0] for d in weeks[0] if d[1] == 6][0]

def unofficial(build_date):
    if build_date.hour < 5:
        build_date = build_date - datetime.timedelta(days=1)
    build_date = datetime.datetime(build_date.year, build_date.month, build_date.day, 5, 0, 0)
    day, month, year = build_date.day, build_date.month, build_date.year
    sunday = first_sunday(year, month)
    if day >= sunday:
        day = sunday
    else:
        month -= 1
        if month == 0:
            month = 12
            year -= 1
        day = first_sunday(year, month)
    return datetime.datetime(year, month, day, build_date.hour, build_date.minute, build_date.second)

print(first_sunday(2016, 2), first_sunday(2016, 3), first_sunday(2000, 1))
print(repr(unofficial(datetime.datetime(2016, 2, 6, 1, 2, 3))))
print(repr(unofficial(datetime.datetime(2016, 2, 8, 5))))
d = datetime.datetime.fromtimestamp(1700000000, datetime.timezone.utc)
print(d.year, d.month, d.day, d.hour, calendar.timegm(unofficial(d).utctimetuple()))
"#);
    assert_eq!(
        out,
        "7 6 2\ndatetime.datetime(2016, 1, 3, 5, 0)\ndatetime.datetime(2016, 2, 7, 5, 0)\n2023 11 14 22 1699160400\n"
    );
}

#[test]
fn optparse_like_pkg_config() {
    let out = run_with(
        r#"
from optparse import OptionParser
parser = OptionParser()
parser.add_option('-d', '--debug', action='store_true')
parser.add_option('-p', action='store', dest='pkg_config', type='string', default='pkg-config')
parser.add_option('-v', action='append', dest='strip_out', type='string')
parser.add_option('--system_libdir', action='store', dest='system_libdir', type='string', default='lib')
(options, args) = parser.parse_args()
print(options.debug, options.pkg_config, options.strip_out, options.system_libdir, args)
"#,
        &[],
        &["-v", "x", "-vy", "--system_libdir=lib64", "glib-2.0", "gtk"],
    )
    .unwrap();
    assert_eq!(
        out,
        "None pkg-config ['x', 'y'] lib64 ['glib-2.0', 'gtk']\n"
    );
}

#[test]
fn json_round_trips() {
    let out = run(r#"
import json
data = json.loads('{"b": [1, 2.5, null, true], "a": "x"}')
print(data["b"], data["a"])
print(json.dumps(data, sort_keys=True))
print(json.dumps([1, "two"]))
"#);
    assert_eq!(
        out,
        "[1, 2.5, None, True] x\n{\"a\": \"x\", \"b\": [1, 2.5, null, true]}\n[1, \"two\"]\n"
    );
}

#[test]
fn classes_define_operators() {
    let out = run(r#"
class V:
    def __init__(self, x):
        self.x = x
    def __add__(self, o):
        return V(self.x + o.x)
    def __eq__(self, o):
        return isinstance(o, V) and self.x == o.x
    def __lt__(self, o):
        return self.x < o.x
    def __neg__(self):
        return V(-self.x)
    def __contains__(self, n):
        return n == self.x
    @classmethod
    def zero(cls):
        return cls(0)

print((V(1) + V(2)).x, V(1) == V(1), V(1) != V(2), V(2) > V(1), (-V(3)).x, 3 in V(3), V.zero().x)
"#);
    assert_eq!(out, "3 True True True -3 True 0\n");
}

#[test]
fn shutil_finds_copies_moves_and_removes() {
    let out = run_with(
        r#"
import os, shutil, subprocess
os.environ["PATH"] = "/opt/bin:/usr/bin"
print(shutil.which("pkg-config"), shutil.which("missing"), shutil.which("/opt/bin/pkg-config"))
print(shutil.copy("/work/a/one.txt", "/work/b"))
print(shutil.copytree("/work/a", "/work/c", ignore=lambda d, names: ["skip.txt"]))
print(sorted(os.listdir("/work/c")))
print(shutil.move("/work/b/one.txt", "/work/moved.txt"), os.path.exists("/work/b/one.txt"))
shutil.rmtree("/work/a")
print(os.path.exists("/work/a"), os.path.exists("/work/a/sub/two.txt"))
os.environ["GREETING"] = "hello"
print(subprocess.check_output(["printenv", "GREETING"]).strip().decode(), os.getenv("GREETING"))
"#,
        &[
            ("/opt/bin/pkg-config", ""),
            ("/work/a/one.txt", "1"),
            ("/work/a/skip.txt", "x"),
            ("/work/a/sub/two.txt", "2"),
            ("/work/b/keep", ""),
        ],
        &[],
    )
    .unwrap();
    assert_eq!(
        out,
        "/opt/bin/pkg-config None /opt/bin/pkg-config\n/work/b/one.txt\n/work/c\n['one.txt', 'sub']\n/work/moved.txt False\nFalse False\nhello hello\n"
    );
}

#[test]
fn chained_comparisons_evaluate_each_operand_once() {
    let out = run(r#"
calls = []
def f(n):
    calls.append(n)
    return n
print(0 < f(1) < 2, len(calls))
print(3 < f(1) < f(2), calls)
print(1 < 2 < 3 > 2 != 5, 1 < 2 > 3 < 4)
"#);
    assert_eq!(out, "True 1\nFalse [1, 1]\nTrue False\n");
}

#[test]
fn names_are_unbound_until_assigned_and_after_del() {
    let out = run(r#"
def f():
    global made
    made = 1
f()
print(made)
x = 3
del x
try:
    print(x)
except NameError:
    print("gone")
def g(flag):
    if flag:
        y = 1
    return y
try:
    g(False)
except NameError:
    print("unassigned")
x = 4
print(x, g(True))
class C:
    len = len
    size = len("abc")
print(C.size)
"#);
    assert_eq!(out, "1\ngone\nunassigned\n4 1\n3\n");
}

#[test]
fn context_managers_see_and_can_suppress_exceptions() {
    let out = run(r#"
class Quiet:
    def __init__(self, swallow):
        self.swallow = swallow
    def __enter__(self):
        return self
    def __exit__(self, kind, value, trace):
        print("exit", kind.__name__ if kind else None, value)
        return self.swallow
with Quiet(True) as q:
    raise ValueError("boom")
print("after")
try:
    with Quiet(False):
        raise KeyError("k")
except KeyError:
    print("raised again")
with Quiet(False):
    pass
"#);
    assert_eq!(
        out,
        "exit ValueError boom\nafter\nexit KeyError 'k'\nraised again\nexit None None\n"
    );
}

#[test]
fn objects_decide_their_own_truth() {
    let out = run(r#"
class F:
    def __bool__(self):
        return False
class Empty:
    def __len__(self):
        return 0
class Plain:
    pass
print(bool(F()), bool(Empty()), bool(Plain()), not F())
if F() or Empty():
    print("wrong")
else:
    print("falsy")
print(any([F(), Empty()]), all([Plain()]), len([x for x in [F(), Plain()] if x]))
"#);
    assert_eq!(out, "False False True True\nfalsy\nFalse True 1\n");
}

#[test]
fn dotted_imports_make_submodules_members() {
    let out = run_with(
        "import pkg.child\nimport pkg.child as c\nprint(pkg.child.value, c.value)\n",
        &[
            ("/work/pkg/__init__.py", ""),
            ("/work/pkg/child.py", "value = 7\n"),
        ],
        &[],
    )
    .unwrap();
    assert_eq!(out, "7 7\n");
}

#[test]
fn files_are_written_as_they_are_written() {
    let out = run(r#"
f = open("/work/out.txt", "w")
f.write("done")
print(open("/work/out.txt").read())
try:
    open("/work/out.txt", "x")
except FileExistsError:
    print("exists")
g = open("/work/new.txt", "x")
g.write("fresh")
g.close()
print(open("/work/new.txt").read())
"#);
    assert_eq!(out, "done\nexists\nfresh\n");
}

#[test]
fn bad_group_references_raise() {
    let out = run(r#"
import re
print(re.sub("(a)", r"<\g<1>\1>", "a"))
try:
    re.sub("(a)", r"\2", "a")
except Exception as e:
    print(type(e).__name__)
"#);
    assert_eq!(out, "<aa>\nValueError\n");
}

#[test]
fn argparse_names_itself_and_fills_a_given_namespace() {
    let out = run(r#"
import argparse
p = argparse.ArgumentParser(prog="tool", description="does things")
p.add_argument("--n", type=int, default=1)
print(p.prog, p.description)
class Holder:
    pass
h = Holder()
back = p.parse_args(["--n", "3"], namespace=h)
print(h.n, back is h)
"#);
    assert_eq!(out, "tool does things\n3 True\n");
}

#[test]
fn shutil_refuses_moves_that_would_lose_data() {
    let out = run_with(
        r#"
import shutil, os
try:
    shutil.move("/work/new/config", "/work/release")
except OSError as e:
    print("refused", open("/work/release/config").read())
try:
    shutil.move("/work/data", "/work/data/backup")
except OSError:
    print("refused", os.path.exists("/work/data/report.txt"))
"#,
        &[
            ("/work/new/config", "new"),
            ("/work/release/config", "old"),
            ("/work/data/report.txt", "r"),
        ],
        &[],
    )
    .unwrap();
    assert_eq!(out, "refused old\nrefused True\n");
}

#[test]
fn append_mode_creates_the_file_and_keeps_contents() {
    let out = run_with(
        r#"
import os
open("/work/new.txt", "a").close()
print(os.path.exists("/work/new.txt"), repr(open("/work/new.txt", "a+").read()))
with open("/work/old.txt", "a") as f:
    f.write("!")
print(open("/work/old.txt").read())
"#,
        &[("/work/old.txt", "kept")],
        &[],
    )
    .unwrap();
    assert_eq!(out, "True ''\nkept!\n");
}

#[test]
fn an_unassigned_local_does_not_read_the_builtin() {
    let out = run(r#"
def f():
    try:
        print(len)
    except UnboundLocalError:
        print("unbound")
    len = 3
    return len
print(f(), len("ab"))
def outer():
    def inner():
        return x
    try:
        inner()
    except UnboundLocalError:
        print("local")
    except NameError:
        print("free")
    x = 1
outer()
"#);
    assert_eq!(out, "unbound\n3 2\nfree\n");
}

#[test]
fn a_child_of_a_namespace_package_imports() {
    let out = run_with(
        "import pkg.child as child\nimport pkg\nprint(child.value, pkg.__file__)\n",
        &[("/work/pkg/child.py", "value = 7\n")],
        &[],
    )
    .unwrap();
    assert_eq!(out, "7 None\n");
}

#[test]
fn truth_methods_must_give_what_python_requires() {
    let out = run(r#"
class Negative:
    def __len__(self):
        return -1
class Number:
    def __bool__(self):
        return 1
class Sized:
    def __len__(self):
        return 0
try:
    bool(Negative())
except ValueError:
    print("value")
try:
    if Number():
        pass
except TypeError:
    print("type")
print(bool(Sized()))
"#);
    assert_eq!(out, "value\ntype\nFalse\n");
}

#[test]
fn named_tuples_of_the_library() {
    let out = run_with(
        r#"
import sys, os
v = sys.version_info
print(v.major, v.minor >= 0, v[0] == v.major, v >= (3, 8), v[:2] == (v.major, v.minor), v.releaselevel)
major, minor, micro, level, serial = v
print(major == v.major, len(v), hasattr(v, '_replace'))
st = os.stat("/work/data.txt")
import stat
print(st.st_size, st[6], st.st_size == st[stat.ST_SIZE], type(st.st_mtime).__name__, type(st[8]).__name__, repr(st).startswith("os.stat_result(st_mode="), "st_ctime=" in repr(st))
print((3, 12, 0, "final", 0) == tuple(v), hasattr((1, 2), "major"))
"#,
        &[("/work/data.txt", "one\ntwo\n")],
        &[],
    )
    .unwrap();
    assert_eq!(
        out,
        "3 True True True True final\nTrue 5 False\n8 8 True float int True True\nTrue False\n"
    );
}

#[test]
fn bytes_are_not_text() {
    let out = run(r#"
b = "a$\"é".encode("utf-8")
print(b, len(b), list(b), b[0], b[1:3], type(b).__name__, isinstance(b, bytes), isinstance(b, str))
print([c for c in "a\"".encode()], 34 in b, b"$" in b, b"x" + b"y", b"ab" * 2, b"a" < b"b")
print(b.decode(), b"a\x00\xff\n'".hex(), repr(b"it's"), b"\x00\xff\t\\")
print(b" a b \n".strip(), b"a  b c".split(), b"a,b".split(b","), b",".join([b"x", b"y"]))
print(b"Hi".upper(), b"abc".startswith(b"a"), b"abc".replace(b"b", b"B"), b"a\r\nb\nc".splitlines())
print(bytes([104, 105]), bytes("hi", "ascii"), bytes(2), ord(b"A"), b"" == "", b"x" == b"x")
print({b"k": 1}[b"k"], "café".encode("latin-1"), b"caf\xe9".decode("latin-1"))
try:
    "é".encode("ascii")
except UnicodeEncodeError:
    print("unicode encode error")
try:
    b"\xff".decode()
except UnicodeDecodeError:
    print("unicode decode error")
"#);
    assert_eq!(
        out,
        concat!(
            "b'a$\"\\xc3\\xa9' 5 [97, 36, 34, 195, 169] 97 b'$\"' bytes True False\n",
            "[97, 34] True True b'xy' b'abab' True\n",
            "a$\"é 6100ff0a27 b\"it's\" b'\\x00\\xff\\t\\\\'\n",
            "b'a b' [b'a', b'b', b'c'] [b'a', b'b'] b'x,y'\n",
            "b'HI' True b'aBc' [b'a', b'b', b'c']\n",
            "b'hi' b'hi' b'\\x00\\x00' 65 False True\n",
            "1 b'caf\\xe9' café\n",
            "unicode encode error\n",
            "unicode decode error\n",
        )
    );
}

#[test]
fn binary_files_read_and_write_bytes() {
    let out = run_with(
        r#"
with open("/work/out.bin", "wb") as f:
    f.write(b"\x00\xffA\n")
data = open("/work/out.bin", "rb").read()
print(data, list(data), open("/work/out.bin", "rb").readline())
try:
    open("/work/x.bin", "wb").write("text")
except TypeError:
    print("text refused")
"#,
        &[],
        &[],
    )
    .unwrap();
    assert_eq!(
        out,
        "b'\\x00\\xffA\\n' [0, 255, 65, 10] b'\\x00\\xffA\\n'\ntext refused\n"
    );
}

#[test]
fn collections_namedtuple() {
    let out = run(r#"
from collections import namedtuple, OrderedDict
Point = namedtuple("Point", "x, y")
Version = namedtuple("Version", ["major", "minor", "patch"], defaults=[0])
p = Point(1, y=2)
v = Version(3, 12)
print(p.x, p.y, p[0], p, p == (1, 2), v.patch, v._fields, v._asdict())
q = p._replace(y=5)
print(q.y, q.x, tuple(q), p.y)
x, y = p
print(x + y, isinstance(p, tuple), OrderedDict([("a", 1)])["a"])
try:
    Point(1)
except TypeError as e:
    print("missing:", e)
try:
    open("/nowhere/file")
except FileNotFoundError as e:
    print(e)
"#);
    assert_eq!(
        out,
        concat!(
            "1 2 1 Point(x=1, y=2) True 0 ('major', 'minor', 'patch') {'major': 3, 'minor': 12, 'patch': 0}\n",
            "5 1 (1, 5) 2\n",
            "3 True 1\n",
            "missing: Point.__new__() missing 1 required positional argument: 'y'\n",
            "[Errno 2] No such file or directory: '/nowhere/file'\n",
        )
    );
}

#[test]
fn bytes_follow_python_at_the_edges() {
    let out = run(r#"
print(list(b'\u0100'), b'\x41\101', b'abc'.find(98), b'abca'.count(97), b'a b c'.split(maxsplit=True))
print(b'\xef\xbf\xbd\xff'.decode('utf-8', 'ignore') == '\ufffd', b'a\xffb'.decode('utf-8', 'replace'), b'a\xffb'.decode('utf-8', 'ignore'))
try:
    b'\xff'.decode('utf-8', 'bogus')
except LookupError:
    print("unknown handler")
"#);
    assert_eq!(
        out,
        "[92, 117, 48, 49, 48, 48] b'AA' 1 2 [b'a', b'b c']\nTrue a\u{fffd}b ab\nunknown handler\n"
    );
}

#[test]
fn subprocess_output_reaches_binary_files_as_bytes() {
    let out = run_with(
        r#"
import subprocess
with open("/work/log.bin", "wb") as f:
    subprocess.run(["echo", "hi"], stdout=f)
print(open("/work/log.bin", "rb").read())
"#,
        &[],
        &[],
    )
    .unwrap();
    assert_eq!(out, "b'hi\\n'\n");
}

#[test]
fn namedtuple_kinds_are_types() {
    let out = run(r#"
import os
from collections import namedtuple
Point = namedtuple("Point", "x y")
p = Point(1, 2)
print(isinstance(p, Point), isinstance((1, 2), Point), isinstance(p, (int, Point)), type(p) is Point, type(p).__name__)
print(namedtuple("R", "a def _b a", rename=True)(1, 2, 3, 4)._fields)
for bad in ("x x", "x def", "x _y"):
    try:
        namedtuple("Bad", bad)
    except ValueError as e:
        print("refused", bad)
try:
    p._replace({"x": 7})
except TypeError:
    print("positional refused")
print(OSError(2, "oops", None), "|", OSError(2, "oops"))
"#);
    assert_eq!(
        out,
        "True False True True Point\n('a', '_1', '_2', '_3')\nrefused x x\nrefused x def\nrefused x _y\npositional refused\n[Errno 2] oops | [Errno 2] oops\n"
    );
}

#[test]
fn subprocess_text_is_decoded_as_asked() {
    let out = run(r#"
import subprocess
print(subprocess.check_output(["latin"]), repr(subprocess.check_output(["latin"], encoding="latin-1")))
print(repr(subprocess.check_output(["latin"], text=True, errors="replace")))
try:
    subprocess.check_output(["latin"], text=True)
except UnicodeDecodeError:
    print("strict refuses")
print(b"ok".decode("utf-8", "no-such-handler"), "ok".encode("ascii", "no-such-handler"))
try:
    b"\xff".decode("utf-8", "no-such-handler")
except LookupError:
    print("handler needed and unknown")
try:
    subprocess.run(["no-such-program"], encoding="not-a-codec")
except LookupError:
    print("codec checked before running")
"#);
    assert_eq!(
        out,
        "b'caf\\xe9\\r\\n' 'café\\n'\n'caf\u{fffd}\\n'\nstrict refuses\nok b'ok'\nhandler needed and unknown\ncodec checked before running\n"
    );
}

#[test]
fn namedtuple_instances_keep_their_type() {
    let out = run(r#"
from collections import namedtuple
p = namedtuple("Point", "x")(1)
q = p._replace(x=2)
print(type(p).__name__, type(q).__name__, q, namedtuple("Caf\u00e9", ["caf\u00e9", "cafe\u0301"])(1, 2), "\u00e9t\u00e9".isidentifier())
"#);
    assert_eq!(
        out,
        "Point Point Point(x=2) Caf\u{e9}(caf\u{e9}=1, cafe\u{301}=2) True\n"
    );
}

#[test]
fn hashlib_digests_match_cpython() {
    let out = run(r#"
import hashlib
print(hashlib.sha256(b"abc").hexdigest())
h = hashlib.md5()
h.update(b"a")
c = h.copy()
h.update(b"bc")
print(h.hexdigest(), c.hexdigest(), h.digest_size, h.name)
print(hashlib.new("SHA1", b"abc").hexdigest(), hashlib.sha512(b"").block_size)
print(hashlib.sha256(b"fooRendererConfiguration1").digest()[:4])
try:
    hashlib.sha256("x")
except TypeError as e:
    print("TypeError")
"#);
    assert_eq!(
        out,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad\n\
         900150983cd24fb0d6963f7d28e17f72 0cc175b9c0f1b6a831c399e269772661 16 md5\n\
         a9993e364706816aba3e25717850c26c9cd0d89d 128\n\
         b'\\xa5\\xbc\\xf9\\xca'\n\
         TypeError\n"
    );
}

#[test]
fn struct_packs_and_unpacks_like_cpython() {
    let out = run(r#"
import struct
print(struct.pack('<L', 1), struct.pack('>hB', -2, 255), struct.calcsize('@bi'), struct.calcsize('<bi'))
print(struct.unpack('<L', b'\xa5\xbc\xf9\xca')[0], struct.unpack('>h2s?', b'\xff\xfeab\x01'))
print(struct.pack('<d', 1.5))
try:
    struct.pack('<B', 256)
except struct.error as e:
    print("error", e)
"#);
    assert_eq!(
        out,
        "b'\\x01\\x00\\x00\\x00' b'\\xff\\xfe\\xff' 8 5\n\
         3405364389 (-2, b'ab', True)\n\
         b'\\x00\\x00\\x00\\x00\\x00\\x00\\xf8?'\n\
         error 'B' format requires 0 <= number <= 255\n"
    );
}

#[test]
fn importlib_imports_dotted_and_relative_names() {
    let out = run_with(
        "import importlib\nm = importlib.import_module('pkg.mod')\nprint(m.NAME)\nr = importlib.import_module('.mod', 'pkg')\nprint(r is m)\n",
        &[
            ("/work/pkg/__init__.py", ""),
            ("/work/pkg/mod.py", "NAME = 'mod'\n"),
        ],
        &[],
    )
    .unwrap();
    assert_eq!(out, "mod\nTrue\n");
}

#[test]
fn struct_edge_cases_match_cpython() {
    let out = run(r#"
import struct
print(struct.pack('0p', b'a'), struct.unpack('0p', b''), struct.pack('5p', b'ab'))
print(struct.unpack_from('<H', b'\x01\x02\x03\x04', -2), struct.unpack_from('<H', b'\x01\x02\x03\x04', 1))
for v in [1.0, 0.1, 65504.0, 1e-7, -2.5, 65520.0 - 1]:
    print(struct.pack('<e', v), struct.unpack('<e', struct.pack('<e', v)))
try:
    struct.pack('<e', 70000.0)
except OverflowError as e:
    print('OverflowError', e)
try:
    struct.calcsize('999999999999999999999999999999B')
except struct.error as e:
    print('error')
try:
    struct.unpack_from('<I', b'', 2 ** 40)
except struct.error as e:
    print('error')
try:
    struct.pack(format='')
except TypeError:
    print('TypeError')
"#);
    assert_eq!(
        out,
        "b'' (b'',) b'\\x02ab\\x00\\x00'\n(1027,) (770,)\nb'\\x00<' (1.0,)\nb'f.' (0.0999755859375,)\nb'\\xff{' (65504.0,)\nb'\\x02\\x00' (1.1920928955078125e-07,)\nb'\\x00\\xc1' (-2.5,)\nb'\\xff{' (65504.0,)\nOverflowError float too large to pack with e format\nerror\nerror\nTypeError\n"
    );
}

/// Half floats round once from the double, on both sides of each binary16
/// midpoint and up to the largest finite value.
#[test]
fn struct_half_floats_round_like_cpython() {
    let out = run(r#"
import struct
vals = [1.0004882821813226, 1.00048828125, 1.0014648437500002, 65519.999, 65504.0, 5.960464477539063e-08, 2.98023223876953125e-08, 2.9802322387695313e-08, 8.940696716308594e-08, 6.097555160522461e-05, 6.103515625e-05, -0.0, 0.0, 1e-300, 3.14159]
for v in vals:
    print(struct.pack('<e', v), struct.unpack('<e', struct.pack('<e', v)))
"#);
    assert_eq!(
        out,
        "b'\\x01<' (1.0009765625,)\nb'\\x00<' (1.0,)\nb'\\x02<' (1.001953125,)\nb'\\xff{' (65504.0,)\nb'\\xff{' (65504.0,)\nb'\\x01\\x00' (5.960464477539063e-08,)\nb'\\x00\\x00' (0.0,)\nb'\\x00\\x00' (0.0,)\nb'\\x02\\x00' (1.1920928955078125e-07,)\nb'\\xff\\x03' (6.097555160522461e-05,)\nb'\\x00\\x04' (6.103515625e-05,)\nb'\\x00\\x80' (-0.0,)\nb'\\x00\\x00' (0.0,)\nb'\\x00\\x00' (0.0,)\nb'HB' (3.140625,)\n"
    );
}

#[test]
fn standard_streams_read_input_and_write_bytes_as_cpython_does() {
    // sys.stdin reads what the program is given; sys.stdout.buffer is one
    // stream, written as raw bytes. The expected output is CPython 3.13's
    // with the same input piped in.
    let memory = Memory::default();
    memory
        .input
        .borrow_mut()
        .extend_from_slice(b"hello\r\nworld\nlast");
    let source = r#"import sys
out = sys.stdout.buffer
print(out is sys.stdout.buffer, sys.stdin.buffer is sys.stdin.buffer)
first = sys.stdin.readline()
rest = sys.stdin.read()
print(repr(first), repr(rest), repr(sys.stdin.read()))
err = sys.stderr.buffer
err.close()
try:
    sys.stderr.buffer.write(b"x")
except ValueError:
    print("closed")
sys.stdout.flush()
out.write(b"\xff\n")
"#;
    run_in(memory.clone(), source, &[], &[]).unwrap();
    assert_eq!(
        memory.raw.borrow().as_slice(),
        b"True True\n'hello\\r\\n' 'world\\nlast' ''\nclosed\n\xff\n"
    );
}

#[test]
fn standard_input_is_read_as_far_as_each_read_needs() {
    // A line read from a pipe its writer keeps open comes back without the
    // pipe closing: readline takes no more than the line.
    let memory = Memory::default();
    memory.input.borrow_mut().extend_from_slice(b"one\ntwo\n");
    let source = "import sys\nprint(repr(sys.stdin.readline()))\n";
    run_in(memory.clone(), source, &[], &[]).unwrap();
    assert_eq!(memory.output.borrow().as_str(), "'one\\n'\n");
    assert_eq!(memory.input.borrow().as_slice(), b"two\n");

    // Text takes up where its binary stream stopped; read(n) counts
    // characters, and read(0) reads nothing. The expected output is
    // CPython 3.13's with the same input piped in.
    let memory = Memory::default();
    memory
        .input
        .borrow_mut()
        .extend_from_slice(b"one\nh\xc3\xa9llo\n");
    let source = r#"import sys
print(repr(sys.stdin.buffer.readline()))
print(repr(sys.stdin.read(2)), repr(sys.stdin.read(0)), repr(sys.stdin.read()))
"#;
    run_in(memory.clone(), source, &[], &[]).unwrap();
    assert_eq!(
        memory.output.borrow().as_str(),
        "b'one\\n'\n'h\u{e9}' '' 'llo\\n'\n"
    );

    // Bytes that are not UTF-8 are refused, as CPython refuses them with
    // strict errors (as a UTF-8 locale gives).
    let source = r#"import sys
try:
    print(repr(sys.stdin.readline()))
    print(repr(sys.stdin.readline()))
except UnicodeDecodeError as e:
    print(type(e).__name__, e)
"#;
    let cases: [(&[u8], &str); 2] = [
        (
            b"a\xffb\n",
            "UnicodeDecodeError 'utf-8' codec can't decode byte 0xff in position 1: \
             invalid start byte\n",
        ),
        (
            b"ok\n\xe2\x82",
            "'ok\\n'\nUnicodeDecodeError 'utf-8' codec can't decode bytes in position 0-1: \
             unexpected end of data\n",
        ),
    ];
    for (input, expected) in cases {
        let memory = Memory::default();
        memory.input.borrow_mut().extend_from_slice(input);
        run_in(memory.clone(), source, &[], &[]).unwrap();
        assert_eq!(memory.output.borrow().as_str(), expected);
    }
}

#[test]
fn standard_input_decodes_with_its_error_handler_and_goes_on_past_a_failed_read() {
    // The expected output is CPython 3.13's with the same input piped in.
    let source = r#"import sys
sys.stdin.reconfigure(errors=sys.argv[1])
print(repr(sys.stdin.readline()), repr(sys.stdin.readline()))
"#;
    let cases = [
        ("replace", "'x\u{fffd}y\\n' '\u{fffd}'\n"),
        ("backslashreplace", "'x\\\\xffy\\n' '\\\\xe2\\\\x82'\n"),
        ("ignore", "'xy\\n' ''\n"),
    ];
    for (handler, expected) in cases {
        let memory = Memory::default();
        memory
            .input
            .borrow_mut()
            .extend_from_slice(b"x\xffy\n\xe2\x82");
        run_in(memory.clone(), source, &[], &[handler]).unwrap();
        assert_eq!(memory.output.borrow().as_str(), expected, "{handler}");
    }

    // A handler that is none, or that only encodes, is refused when a byte
    // needs it, as CPython refuses it.
    let source = r#"import sys
sys.stdin.reconfigure(errors=sys.argv[1])
try:
    sys.stdin.readline()
except Exception as e:
    print(type(e).__name__, e)
"#;
    let cases = [
        (
            "nonexistent",
            "LookupError unknown error handler name 'nonexistent'\n",
        ),
        (
            "xmlcharrefreplace",
            "TypeError don't know how to handle UnicodeDecodeError in error callback\n",
        ),
    ];
    for (handler, expected) in cases {
        let memory = Memory::default();
        memory.input.borrow_mut().extend_from_slice(b"\xff\n");
        run_in(memory.clone(), source, &[], &[handler]).unwrap();
        assert_eq!(memory.output.borrow().as_str(), expected, "{handler}");
    }

    // A read that fails uses up its input, so the next read goes on past
    // it. (CPython's fails on its whole 8 KiB chunk, so there the next
    // read gives ''; here a read takes one line.)
    let memory = Memory::default();
    memory.input.borrow_mut().extend_from_slice(b"a\xffb\nok\n");
    let source = r#"import sys
try:
    sys.stdin.readline()
except UnicodeDecodeError:
    print("refused")
print(repr(sys.stdin.readline()))
"#;
    run_in(memory.clone(), source, &[], &[]).unwrap();
    assert_eq!(memory.output.borrow().as_str(), "refused\n'ok\\n'\n");
}

#[test]
fn files_and_standard_streams_answer_as_cpython_does() {
    // The expected output is CPython 3.13's, with the same input piped in.
    let memory = Memory::default();
    let source = r#"import io
f = open("data.txt", "w+")
print(f.mode, f.readable(), f.writable())
f.close()
g = open("data.txt", "rb")
print(g.mode, type(g) is g.__class__, f.__class__.__name__)
g.close()
"#;
    run_in(memory.clone(), source, &[], &[]).unwrap();
    assert_eq!(
        memory.output.borrow().as_str(),
        "w+ True True\nrb True TextIOWrapper\n"
    );

    // A binary file reports its mode as CPython spells it, and is the io
    // class its mode makes it; a mode CPython refuses is refused alike.
    let memory = Memory::default();
    let source = r#"import io, os
open("data.bin", "wb").close()
for mode in ["wb+", "ab+", "xb+", "ab", "rb", "w+", "+w", "rt"]:
    if "x" in mode:
        os.remove("data.bin")
    f = open("data.bin", mode)
    print(mode, f.mode, f.__class__.__name__, type(f) is f.__class__, f.readable(), f.writable())
    f.close()
for mode in ["q", "rr", "rbt", "rw", "b"]:
    try:
        open("data.bin", mode)
    except ValueError as e:
        print(mode, e)
f = open("data.bin", "wb+")
f.write(b"abc")
print(isinstance(f, io.BufferedRandom), isinstance(f, io.BufferedReader), isinstance(f, io.BufferedIOBase))
f.close()
"#;
    run_in(memory.clone(), source, &[], &[]).unwrap();
    assert_eq!(
        memory.output.borrow().as_str(),
        "wb+ rb+ BufferedRandom True True True
ab+ ab+ BufferedRandom True True True
xb+ xb+ BufferedRandom True True True
ab ab BufferedWriter True False True
rb rb BufferedReader True True False
w+ w+ TextIOWrapper True True True
+w +w TextIOWrapper True True True
rt rt TextIOWrapper True True False
q invalid mode: 'q'
rr invalid mode: 'rr'
rbt can't have text and binary mode at once
rw must have exactly one of create/read/write/append mode
b Must have exactly one of create/read/write/append mode and at most one plus
True False True
"
    );

    // Handlers Python has for other uses refuse bytes that are not UTF-8.
    let source = r#"import sys
sys.stdin.reconfigure(errors=sys.argv[1])
try:
    sys.stdin.readline()
except Exception as e:
    print(type(e).__name__)
"#;
    for (handler, expected) in [
        ("surrogatepass", "UnicodeDecodeError\n"),
        ("namereplace", "TypeError\n"),
    ] {
        let memory = Memory::default();
        memory.input.borrow_mut().extend_from_slice(b"\xff\n");
        run_in(memory.clone(), source, &[], &[handler]).unwrap();
        assert_eq!(memory.output.borrow().as_str(), expected, "{handler}");
    }

    // Closing the bytes under standard input closes it.
    let memory = Memory::default();
    memory.input.borrow_mut().extend_from_slice(b"rest\n");
    let source = r#"import sys
sys.stdin.buffer.close()
try:
    sys.stdin.read(1)
except ValueError as e:
    print("ValueError", e)
"#;
    run_in(memory.clone(), source, &[], &[]).unwrap();
    assert_eq!(
        memory.output.borrow().as_str(),
        "ValueError I/O operation on closed file.\n"
    );

    // Iterating cannot raise, so bytes that are not UTF-8 are replaced
    // (CPython's surrogateescape gives '\udcff', which text here cannot
    // hold) and every line is still given.
    let memory = Memory::default();
    memory
        .input
        .borrow_mut()
        .extend_from_slice(b"ok\nbad\xff\nlast\n");
    run_in(
        memory.clone(),
        "import sys\nprint(list(sys.stdin))\n",
        &[],
        &[],
    )
    .unwrap();
    assert_eq!(
        memory.output.borrow().as_str(),
        "['ok\\n', 'bad\u{fffd}\\n', 'last\\n']\n"
    );

    // Handlers that give text are used while iterating, as CPython uses
    // them.
    let source = "import sys\nsys.stdin.reconfigure(errors=sys.argv[1])\nprint(list(sys.stdin))\n";
    for (handler, expected) in [
        ("ignore", "['ok\\n']\n"),
        ("backslashreplace", "['ok\\\\xff\\n']\n"),
    ] {
        let memory = Memory::default();
        memory.input.borrow_mut().extend_from_slice(b"ok\xff\n");
        run_in(memory.clone(), source, &[], &[handler]).unwrap();
        assert_eq!(memory.output.borrow().as_str(), expected, "{handler}");
    }
}

#[test]
fn reconfigure_changes_how_text_is_written_and_read_as_cpython_does() {
    // The expected output is CPython 3.13's.
    let memory = Memory::default();
    memory
        .files
        .borrow_mut()
        .insert("/work/a.bin".into(), b"\x80\x81".to_vec());
    let source = r#"import sys
f = open("/work/a.bin", encoding="latin1")
f.reconfigure(encoding="cp1252", errors="replace")
print(repr(f.read()))
f = open("/work/a.bin", encoding="cp1252")
f.reconfigure(encoding="latin1")
print(f.read() == "\x80\x81")
sys.stdout.reconfigure(encoding="cp1252")
print("€")
out = sys.stdout
sys.stdout = None
print("gone")
sys.stdout = out
print("back")
"#;
    run_in(memory.clone(), source, &[], &[]).unwrap();
    assert_eq!(
        memory.raw.borrow().as_slice(),
        b"'\xe2\x82\xac\xef\xbf\xbd'\nTrue\n\x80\nback\n"
    );
}

#[test]
fn the_standard_streams_end_their_lines_as_they_are_reconfigured_to() {
    // The expected output is CPython 3.13's with the same input piped in:
    // standard input is read as it comes, and what is printed and written
    // has each `\n` made the ending asked for.
    let source = r#"import sys
print(repr(sys.stdin.readline()), repr(sys.stdin.read()), sys.stdin.newlines)
sys.stdout.reconfigure(newline='\r\n')
print('one')
print(sys.stdout.write('two\nthree\r\n'))
print('four', end='')
sys.stdout.reconfigure(newline='\r')
print()
sys.stdout.reconfigure(newline=None)
print('five')
sys.stdout.reconfigure(newline='')
print('six')
sys.stderr.reconfigure(newline='\r\n')
print('err', file=sys.stderr)
sys.stderr.write('more\n')
"#;
    let memory = Memory::default();
    memory
        .input
        .borrow_mut()
        .extend_from_slice(b"in\r\nput\rs\n");
    run_in(memory.clone(), source, &[], &[]).unwrap();
    assert_eq!(
        memory.raw.borrow().as_slice(),
        b"'in\\r\\n' 'put\\rs\\n' None\none\r\ntwo\r\nthree\r\r\n11\r\nfour\rfive\nsix\n"
    );
    assert_eq!(memory.errors.borrow().as_str(), "err\r\nmore\r\n");
}

#[test]
fn standard_input_read_any_way_reads_an_ending_once_however_it_arrives() {
    // The expected output is CPython 3.13's with the same input piped in.
    // The input comes a byte at a time when a character at a time is
    // asked for, so a `\r\n` arrives in two halves.
    let source = r#"import sys
sys.stdin.reconfigure(newline=None)
print([sys.stdin.read(1) for _ in range(6)], repr(sys.stdin.readline()), repr(sys.stdin.read(3)), repr(sys.stdin.read()))
"#;
    let memory = Memory::default();
    memory
        .input
        .borrow_mut()
        .extend_from_slice(b"a\r\nb\rc\n\r\nline\r\nxy\r\nz\r");
    run_in(memory.clone(), source, &[], &[]).unwrap();
    assert_eq!(
        memory.output.borrow().as_str(),
        "['a', '\\n', 'b', '\\n', 'c', '\\n'] '\\n' 'lin' 'e\\nxy\\nz\\n'\n"
    );

    // By line, any way its lines may end.
    let source = r#"import sys
sys.stdin.reconfigure(newline=sys.argv[1] or None)
print([sys.stdin.readline() for _ in range(3)], repr(sys.stdin.read(2)))
"#;
    let cases = [
        ("", "['a\\n', 'b\\n', 'c\\n'] '\\nd'\n"),
        ("\r", "['a\\r', '\\nb\\r', 'c\\n\\r'] '\\nd'\n"),
        ("\r\n", "['a\\r\\n', 'b\\rc\\n\\r\\n', 'd\\re\\n'] ''\n"),
    ];
    for (newline, expected) in cases {
        let memory = Memory::default();
        memory
            .input
            .borrow_mut()
            .extend_from_slice(b"a\r\nb\rc\n\r\nd\re\n");
        run_in(memory.clone(), source, &[], &[newline]).unwrap();
        assert_eq!(memory.output.borrow().as_str(), expected, "{newline:?}");
    }

    // The bytes under it are as they come, a line of them ending at
    // `\n` only, on every system.
    let memory = Memory::default();
    memory.input.borrow_mut().extend_from_slice(b"a\rb\nc");
    let source = "import sys\nprint(sys.stdin.buffer.readline(), sys.stdin.buffer.read())\n";
    run_in(memory.clone(), source, &[], &[]).unwrap();
    assert_eq!(memory.output.borrow().as_str(), "b'a\\rb\\n' b'c'\n");
}

#[test]
fn os_access_says_whether_a_path_is_there_and_usable() {
    let out = run_with(
        r#"
import os
print(os.access("/work/data.txt", os.F_OK), os.access("/work/data.txt", os.R_OK | os.W_OK))
print(os.access("/work/missing", os.F_OK), os.access("/work", os.X_OK))
print(os.access("/work/data.txt", 8), os.access("/work/data.txt", True))
"#,
        &[("/work/data.txt", "x")],
        &[],
    )
    .unwrap();
    assert_eq!(out, "True True\nFalse True\nFalse True\n");
}

#[test]
fn clang_cindex_finds_the_source_among_flags_and_shows_macros_when_asked() {
    let out = run_with(
        r#"
import clang.cindex as ci
idx = ci.Index.create()
tu = idx.parse(None, ["/work/main.cc", "-I", "/work/include", "-std=c++17"])
top = list(tu.cursor.get_children())
x = top[-1]
print(tu.spelling, x.spelling, x.semantic_parent.spelling, x.lexical_parent.kind)
print(any(c.kind == ci.CursorKind.MACRO_DEFINITION for c in top))
tu = idx.parse("/work/main.cc", ["-I", "/work/include"],
               options=ci.TranslationUnit.PARSE_DETAILED_PROCESSING_RECORD)
print(any(c.kind == ci.CursorKind.MACRO_DEFINITION for c in tu.cursor.get_children()))
"#,
        &[
            ("/work/main.cc", "#include \"n.h\"\nstruct n::X {};\n"),
            ("/work/include/n.h", "namespace n { struct X; }\n"),
        ],
        &[],
    )
    .unwrap();
    assert_eq!(
        out,
        "/work/main.cc X n CursorKind.TRANSLATION_UNIT\nFalse\nTrue\n"
    );
}

#[test]
fn an_augmented_assignment_changes_a_list_for_every_name_it_has() {
    let out = run(r#"
def grow(out):
    out += ["x"]
    out *= 2
grown = []
grow(grown)
keys = {1}
same = keys
keys |= {2}
print(grown, sorted(same), keys is same)
"#);
    assert_eq!(out, "['x', 'x'] [1, 2] True\n");
}

#[test]
fn an_augmented_assignment_evaluates_its_target_once_and_asks_its_class() {
    let out = run(r#"
calls = []
def note(what, value):
    calls.append(what)
    return value
class Tally:
    def __init__(self):
        self.seen = []
    def __iadd__(self, other):
        self.seen.append(other)
        return self
class Declines:
    def __iadd__(self, other):
        return NotImplemented
    def __add__(self, other):
        return "added"
items = [Tally(), Declines()]
note("target", items)[note("key", 0)] += note("value", 1)
items[1] += 1
print(calls, items[0].seen, items[1])
"#);
    assert_eq!(out, "['target', 'key', 'value'] [1] added\n");
}

#[test]
fn an_assignment_evaluates_its_value_before_its_target() {
    let out = run(r#"
calls = []
def note(what, value):
    calls.append(what)
    return value
class Box:
    pass
note("target", Box()).field = note("value", 1)
note("list", [0, 1])[note("start", 0):note("stop", 1)] = note("values", [5])
print(calls)
"#);
    assert_eq!(
        out,
        "['value', 'target', 'values', 'list', 'start', 'stop']\n"
    );
}

#[test]
fn a_field_of_an_f_string_shows_its_expression_and_takes_its_width_from_another() {
    let out = run(r#"
count, width, flag = 5, 6, True
print(f"{count = }|{count=:03d}|{'ab'=}|{'ab':{width}}|{flag}|{count:4}|{flag:3}|")
print("\N{BULLET} \N{latin small letter a}", "{:5}|{}".format(2.5, flag))
"#);
    assert_eq!(
        out,
        "count = 5|count=005|'ab'='ab'|ab    |True|   5|  1|\n\u{2022} a   2.5|True\n"
    );
}

#[test]
fn a_character_unicode_does_not_name_is_refused() {
    let err = run_with("print('\\N{NO SUCH CHARACTER NAME}')\n", &[], &[]).unwrap_err();
    assert!(
        err.contains("unknown Unicode character name: \\N{NO SUCH CHARACTER NAME}"),
        "{err}"
    );
}

#[test]
fn taking_a_sequence_apart_checks_how_many_values_it_has() {
    let out = run(r#"
for line in ("k=v", "no equals", "a=b=c"):
    try:
        key, value = line.split("=")
        print(key, value)
    except ValueError as error:
        print("ValueError:", error)
try:
    raise 5
except TypeError as error:
    print("TypeError:", error)
try:
    int("12", 99)
except ValueError as error:
    print("ValueError:", error)
"#);
    assert_eq!(
        out,
        "k v\nValueError: not enough values to unpack (expected 2, got 1)\nValueError: too many values to unpack (expected 2)\nTypeError: exceptions must derive from BaseException\nValueError: int() base must be >= 2 and <= 36, or 0\n"
    );
}

#[test]
fn a_first_write_at_the_end_keeps_what_another_handle_added() {
    // An environment with no write at a place of its own: the write goes
    // through reading the file and writing it back. The expected output
    // is CPython 3's.
    let source = r#"
with open("/work/data.bin", "wb") as f:
    f.write(b"abc")
f = open("/work/data.bin", "r+b")
f.seek(0, 2)
with open("/work/data.bin", "ab") as g:
    g.write(b"def")
f.write(b"")
f.flush()
print(open("/work/data.bin", "rb").read())
f.write(b"X")
f.close()
print(open("/work/data.bin", "rb").read())

with open("/work/data.txt", "w") as f:
    f.write("abc")
f = open("/work/data.txt", "r+")
f.seek(0, 2)
with open("/work/data.txt", "a") as g:
    g.write("def")
f.write("")
f.flush()
print(repr(open("/work/data.txt").read()))
f.write("X")
f.close()
print(repr(open("/work/data.txt").read()))
"#;
    assert_eq!(run(source), "b'abcdef'\nb'abcXef'\n'abcdef'\n'abcXef'\n");
}

/// `struct.Struct` reads a format once and packs and unpacks by it, and
/// `pack_into` writes into a buffer: the output is CPython's.
#[test]
fn a_struct_packs_and_unpacks_by_its_format() {
    let out = run(r#"import struct

s = struct.Struct(">B")
int2byte = s.pack
print(int2byte(65), s.size, s.format, repr(s))
t = struct.Struct(b"<hI")
print(t.format, t.size, t.pack(-2, 7), t.unpack(t.pack(-2, 7)))
print(t.unpack_from(b"\x00" + t.pack(5, 6), 1), list(t.iter_unpack(t.pack(1, 2) + t.pack(3, 4))))
buffer = bytearray(10)
t.pack_into(buffer, 2, 258, 3)
print(bytes(buffer))
struct.pack_into(">H", buffer, -2, 0xABCD)
print(bytes(buffer))
for bad in [lambda: struct.pack_into(">I", buffer, 8, 1),
            lambda: struct.pack_into(">I", buffer, -2, 1),
            lambda: struct.pack_into(">I", buffer, -20, 1),
            lambda: struct.Struct("<z"),
            lambda: s.pack(1, 2)]:
    try:
        bad()
    except struct.error as e:
        print("error:", e)
try:
    struct.Struct(3)
except TypeError as e:
    print("TypeError:", e)
print(struct.calcsize("@ih"), struct.pack("<2s", b"abc"), struct.unpack("!H", b"\x01\x02"))
print(sorted(n for n in struct.__all__))
"#);
    assert_eq!(
        out,
        "b'A' 1 >B Struct('>B')\n<hI 6 b'\\xfe\\xff\\x07\\x00\\x00\\x00' (-2, 7)\n(5, 6) [(1, 2), (3, 4)]\nb'\\x00\\x00\\x02\\x01\\x03\\x00\\x00\\x00\\x00\\x00'\nb'\\x00\\x00\\x02\\x01\\x03\\x00\\x00\\x00\\xab\\xcd'\nerror: pack_into requires a buffer of at least 12 bytes for packing 4 bytes at offset 8 (actual buffer size is 10)\nerror: no space to pack 4 bytes at offset -2\nerror: offset -20 out of range for 10-byte buffer\nerror: bad char in struct format\nerror: pack expected 1 items for packing (got 2)\nTypeError: Struct() argument 1 must be a str or bytes object, not int\n6 b'ab' (258,)\n['Struct', 'calcsize', 'error', 'iter_unpack', 'pack', 'pack_into', 'unpack', 'unpack_from']\n"
    );
}

/// `struct` reads bytearrays and arrays as the bytes they hold, `pack_into`
/// writes at a byte offset whatever a buffer's items are, and a `Struct`
/// does what the functions do: the output is CPython's.
#[test]
fn struct_reads_and_writes_buffers_as_their_bytes() {
    let out = run(r#"import array
import struct

# Buffers that are not bytes: a bytearray and arrays are read as their bytes.
b = bytearray(b"\x01\x00\x02\x00\x03\x00\x04\x00")
print(struct.unpack("<4H", b))
print(struct.unpack_from("<H", b, 2))
print(list(struct.iter_unpack("<H", b)))
a = array.array("H", [1, 2, 3, 4])
print(struct.unpack("=4H", a))
print(struct.unpack_from("=H", a, 4))
print(list(struct.iter_unpack("=HH", a)))

# pack_into writes bytes at a byte offset, whatever the items are.
struct.pack_into("<H", b, 2, 0x0a0b)
print(b)
struct.pack_into("<H", b, -2, 0x0c0d)
print(b)
a = array.array("I", [0, 0, 0])
print(len(a), a.itemsize)
struct.pack_into("=H", a, 2, 0xffff)
print(a.tolist())
struct.pack_into("=I", a, 6, 0x11223344)
print([hex(v) for v in a.tolist()])
struct.pack_into("=B", a, -1, 0x7f)
print([hex(v) for v in a.tolist()])
d = array.array("d", [1.5, 2.5])
struct.pack_into("=d", d, 8, 4.25)
print(d.tolist())
for bad in [
    lambda: struct.pack_into("=I", a, 10, 1),
    lambda: struct.pack_into("=I", a, -13, 1),
    lambda: struct.pack_into("=I", a, -2, 1),
    lambda: struct.pack_into("=I", b"abcdefgh", 0, 1),
    lambda: struct.pack_into("=I", [0, 0, 0, 0], 0, 1),
    lambda: struct.unpack("=I", "abcd"),
]:
    try:
        bad()
    except (struct.error, TypeError) as e:
        print(type(e).__name__, e)

# A Struct reads its format once and does what the functions do.
s = struct.Struct("<HI")
print(s.format, s.size)
packed = s.pack(7, 9)
print(packed, s.unpack(packed), s.unpack(bytearray(packed)))
room = bytearray(8)
s.pack_into(room, 2, 1, 2)
print(room, s.unpack_from(room, 2))
print(list(s.iter_unpack(packed + packed)))
print(struct.Struct(b">h").format, struct.calcsize(s.format))
try:
    struct.Struct("<z")
except struct.error as e:
    print("error", e)

# Arrays of bytes are arrays: the bytes go into their items.
for code in "Bb":
    small = array.array(code, [0] * 6)
    struct.pack_into("<H", small, 1, 0x0102)
    struct.pack_into("<b", small, -1, -3)
    print(code, small.tolist(), struct.unpack_from("<H", small, 1))
"#);
    assert_eq!(
        out,
        r#"(1, 2, 3, 4)
(2,)
[(1,), (2,), (3,), (4,)]
(1, 2, 3, 4)
(3,)
[(1, 2), (3, 4)]
bytearray(b'\x01\x00\x0b\n\x03\x00\x04\x00')
bytearray(b'\x01\x00\x0b\n\x03\x00\r\x0c')
3 4
[4294901760, 0, 0]
['0xffff0000', '0x33440000', '0x1122']
['0xffff0000', '0x33440000', '0x7f001122']
[1.5, 4.25]
error pack_into requires a buffer of at least 14 bytes for packing 4 bytes at offset 10 (actual buffer size is 12)
error offset -13 out of range for 12-byte buffer
error no space to pack 4 bytes at offset -2
TypeError argument must be read-write bytes-like object, not bytes
TypeError argument must be read-write bytes-like object, not list
TypeError a bytes-like object is required, not 'str'
<HI 6
b'\x07\x00\t\x00\x00\x00' (7, 9) (7, 9)
bytearray(b'\x00\x00\x01\x00\x02\x00\x00\x00') (1, 2)
[(7, 9), (7, 9)]
>h 6
error bad char in struct format
B [0, 2, 1, 0, 0, 253] (258,)
b [0, 2, 1, 0, 0, -3] (258,)
"#
    );
}

/// `os.execv` runs a program in this one's place: with the environment as
/// the program has left it (or the one given), its output where this
/// program's goes, and nothing of this program after it but its status.
#[test]
fn exec_runs_a_program_in_this_ones_place() {
    let err = run_with(
        r#"
import os
os.environ["GREETING"] = "hello"
print("before")
os.execv("printenv", ["the name it is given", "GREETING"])
print("never")
"#,
        &[],
        &[],
    )
    .unwrap_err();
    assert_eq!(err, "before\nhello\n: ended with status 0");
    let err = run_with(
        "import os\nos.execve('printenv', ['printenv', 'X'], {'X': 'given'})\n",
        &[],
        &[],
    )
    .unwrap_err();
    assert_eq!(err, "given\n: ended with status 0");
    // The status the program ends with is this one's.
    let err = run_with("import os\nos.execvp('false', ['false'])\n", &[], &[]).unwrap_err();
    assert_eq!(err, ": ended with status 1");
    // A program that cannot be run is an error, and this one goes on.
    let out = run(r#"
import os
try:
    os.execv("nowhere", ["nowhere"])
except FileNotFoundError:
    print("not found")
try:
    os.execv("echo", [])
except ValueError as e:
    print(e)
"#);
    assert_eq!(out, "not found\nexecv() arg 2 must not be empty\n");
}

/// The program `exec` runs is the file at the path, told the name its
/// arguments give it, which need not be the path.
#[test]
fn exec_tells_the_program_the_name_it_is_given() {
    let err = run_with(
        "import os\nos.execv('name', ['another name', 'x'])\n",
        &[],
        &[],
    )
    .unwrap_err();
    assert_eq!(err, "another name\n: ended with status 0");
    let err = run_with("import os\nos.execvpe('name', ['a third'], {})\n", &[], &[]).unwrap_err();
    assert_eq!(err, "a third\n: ended with status 0");
}

/// The program `exec` runs reads on from this one's standard input: what
/// this one has not read is there for it.
#[test]
fn exec_hands_on_standard_input() {
    let memory = Memory::default();
    memory
        .input
        .borrow_mut()
        .extend_from_slice(b"first\nsecond\nthird\n");
    let err = run_in(
        memory,
        r#"
import os, sys
print("read", sys.stdin.readline(), end="")
os.execv("cat", ["cat"])
"#,
        &[],
        &[],
    )
    .unwrap_err();
    assert_eq!(err, "read first\nsecond\nthird\n: ended with status 0");
}

/// Once another program has taken its place, nothing of this one runs:
/// no handler takes its end, however wide, and no `finally` body or
/// context manager sees it. `os._exit` leaves the same way.
#[test]
fn nothing_runs_after_exec_or_exit_in_place() {
    for (leave, shown, status) in [
        ("os.execv('echo', ['echo', 'ran'])", "ran\n", 0),
        ("os._exit(3)", "", 3),
    ] {
        let err = run_with(
            &format!(
                r#"
import os

class Held:
    def __enter__(self):
        return self
    def __exit__(self, *raised):
        print("left")
        return True

def leave():
    try:
        with Held():
            try:
                {leave}
            except BaseException:
                print("handled")
            finally:
                print("finally")
    except SystemExit:
        print("exit handled")
    finally:
        print("outer finally")

try:
    leave()
except:
    print("handled outside")
print("after")
"#
            ),
            &[],
            &[],
        )
        .unwrap_err();
        assert_eq!(err, format!("{shown}: ended with status {status}"));
    }
}
