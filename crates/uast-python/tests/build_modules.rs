//! The standard library modules build scripts use, answering as CPython
//! does (the expectations are CPython's own output) and failing loudly
//! where they stop.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use uast_python::ScriptRun;

fn directory(name: &str) -> PathBuf {
    let root =
        std::env::temp_dir().join(format!("uast-python-modules-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    std::fs::canonicalize(&root).unwrap()
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Runs `source` as a script in a directory of its own.
fn run(name: &str, source: &str) -> ScriptRun {
    let root = directory(name);
    std::fs::write(root.join("main.py"), source).unwrap();
    let run = ScriptRun::of(&text(&root.join("main.py")), &[], &text(&root)).unwrap();
    let _ = std::fs::remove_dir_all(&root);
    run
}

#[test]
fn mimetypes_answers_from_its_own_table_and_reads_no_machine_files() {
    // Nothing for init() to read: the machine's MIME files are not named.
    let run = run(
        "mimetypes",
        r#"
import mimetypes
print(mimetypes.knownfiles)
print(mimetypes.guess_type("a.json"), mimetypes.guess_type("b.js"), mimetypes.guess_type("c.weird-ext"), mimetypes.guess_extension("text/html"))
mimetypes.init()
print(mimetypes.guess_type("d.html"))
"#,
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "[]\n('application/json', None) ('text/javascript', None) (None, None) .html\n('text/html', None)\n"
    );
}

#[test]
fn csv_writes_fields_as_cpython_does() {
    let run = run(
        "csv",
        r#"
import csv, io
s = io.StringIO()
w = csv.writer(s, quoting=csv.QUOTE_NONNUMERIC, lineterminator='\n')
w.writerow(["Library Name", 'say "hi"', "a,b", 3, 2.5, True, None, ""])
w.writerow([])
w.writerow([""])
print(repr(s.getvalue()))
s = io.StringIO()
w = csv.writer(s)
w.writerow(["plain", "a,b", 'q"q', "line\nbreak", "", None, 1.0, "  sp"])
w.writerow([""])
w.writerows([[1, 2], ["x"]])
print(repr(s.getvalue()))
s = io.StringIO()
csv.writer(s, delimiter=';', quoting=csv.QUOTE_ALL).writerow(["a", 1, None])
print(repr(s.getvalue()))
s = io.StringIO()
csv.writer(s, quoting=csv.QUOTE_NONE, escapechar='\\').writerow(["a,b", 'c"d'])
print(repr(s.getvalue()))
try:
    csv.writer(io.StringIO(), quoting=csv.QUOTE_NONE).writerow(["a,b"])
except csv.Error as e:
    print("Error", e)
print(csv.QUOTE_MINIMAL, csv.QUOTE_ALL, csv.QUOTE_NONNUMERIC, csv.QUOTE_NONE)
s = io.StringIO()
d = csv.DictWriter(s, ["name", "n"])
d.writeheader()
d.writerow({"name": "x", "n": 1})
print(repr(s.getvalue()))
try:
    csv.reader(io.StringIO("a,b"))
except NotImplementedError as e:
    print("NotImplementedError", e)
"#,
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        concat!(
            "'\"Library Name\",\"say \"\"hi\"\"\",\"a,b\",3,2.5,True,\"\",\"\"\\n\\n\"\"\\n'\n",
            "'plain,\"a,b\",\"q\"\"q\",\"line\\nbreak\",,,1.0,  sp\\r\\n\"\"\\r\\n1,2\\r\\nx\\r\\n'\n",
            "'\"a\";\"1\";\"\"\\r\\n'\n",
            "'a\\\\,b,c\\\\\"d\\r\\n'\n",
            "Error need to escape, but no escapechar set\n",
            "0 1 2 3\n",
            "'name,n\\r\\nx,1\\r\\n'\n",
            "NotImplementedError csv.reader is not implemented here\n",
        )
    );
}

#[test]
fn arrays_hold_and_write_their_c_types() {
    let run = run(
        "array",
        r#"
import array, io
a = array.array('f', [1.5, 2.25, 0.1])
print(a.typecode, a.itemsize, len(a), a.tobytes().hex(), list(a))
b = array.array('i', [1, -2])
b.append(3)
b.extend([4])
print(b.tobytes().hex(), b[1], b.tolist(), repr(b))
print(array.array('d').itemsize, array.array('l').itemsize, array.array('B', b'\x01\x02').tolist(), array.array('H', [1]).itemsize)
c = array.array('h')
c.frombytes(b'\x01\x00\x02\x00')
print(c.tolist(), repr(array.array('d')), array.array('i', [1, 2]) == array.array('i', [1, 2]), array.array('i', [1, 2])[0:1])
print(array.array('d', [True]), array.array('f', [False]), array.array('i', [True]), array.array('B', [True]))
f = io.BytesIO()
array.array('f', [0.5]).tofile(f)
print(f.getvalue().hex())
for attempt in (
    lambda: array.array('B', [256]),
    lambda: array.array('B', [-1]),
    lambda: array.array('i', 'ab'),
    lambda: array.array('i', [1.5]),
    lambda: array.array('i', [1]).extend(array.array('h', [1])),
    lambda: array.array('h').frombytes(b'\x01'),
    lambda: array.array('z'),
    lambda: array.array('u', 'ab'),
):
    try:
        attempt()
        print("allowed")
    except Exception as e:
        print(type(e).__name__, e)
"#,
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        concat!(
            "f 4 3 0000c03f00001040cdcccc3d [1.5, 2.25, 0.10000000149011612]\n",
            "01000000feffffff0300000004000000 -2 [1, -2, 3, 4] array('i', [1, -2, 3, 4])\n",
            "8 8 [1, 2] 2\n",
            "[1, 2] array('d') True array('i', [1])\n",
            "array('d', [1.0]) array('f', [0.0]) array('i', [1]) array('B', [1])\n",
            "0000003f\n",
            "OverflowError unsigned byte integer is greater than maximum\n",
            "OverflowError unsigned byte integer is less than minimum\n",
            "TypeError cannot use a str to initialize an array with typecode 'i'\n",
            "TypeError 'float' object cannot be interpreted as an integer\n",
            "TypeError can only extend with array of same kind\n",
            "ValueError bytes length not a multiple of item size\n",
            "ValueError bad typecode (must be b, B, u, w, h, H, i, I, l, L, q, Q, f or d)\n",
            "NotImplementedError array type code 'u' is not implemented here\n",
        )
    );
}

#[test]
fn unicodedata_tells_a_characters_category() {
    let run = run(
        "unicodedata",
        r#"
import unicodedata
for ch in ['A', 'a', 'ǅ', 'ʰ', '中', 'Ⅻ', '5', '̀', 'ः', '_', ' ', '$', '€', '\u2028', '\x00']:
    print(unicodedata.category(ch), end=' ')
print()
for bad in ('ab', 1):
    try:
        unicodedata.category(bad)
    except TypeError as e:
        print("TypeError")
try:
    unicodedata.normalize("NFC", "a")
except AttributeError:
    print("AttributeError")
"#,
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "Lu Ll Lt Lm Lo Nl Nd Mn Mc Pc Zs Sc Sc Zl Cc \nTypeError\nTypeError\nAttributeError\n"
    );
}

#[test]
fn exit_functions_run_last_first_and_keep_the_status() {
    let run = run(
        "atexit",
        r#"
import atexit, sys
def first(): print("first")
def second(tag, end=""): print("second", tag + end)
def broken(): raise ValueError("boom")
atexit.register(first)
atexit.register(broken)
atexit.register(second, "a", end="!")
atexit.register(print, "unregistered")
atexit.unregister(print)
print("program", atexit._ncallbacks())
sys.exit(3)
"#,
    );
    assert_eq!(run.stdout, "program 3\nsecond a!\nfirst\n");
    assert_eq!(run.status, 3);
    // CPython names the function by its repr (`<function broken at
    // 0x...>`); the address is the machine's, so only the name is held to.
    assert!(
        run.stderr
            .starts_with("Exception ignored in atexit callback <function ")
            && run
                .stderr
                .lines()
                .next()
                .is_some_and(|l| l.contains("broken")),
        "{}",
        run.stderr
    );
    assert!(run.stderr.contains("ValueError: boom"), "{}", run.stderr);
    // After an uncaught exception too, its traceback first.
    let run = run_raising();
    assert_eq!(run.stdout, "after\n");
    assert_eq!(run.status, 1);
    assert!(run.stderr.ends_with("KeyError: 'k'\n"), "{}", run.stderr);
}

fn run_raising() -> ScriptRun {
    run(
        "atexit-raise",
        "import atexit\natexit.register(print, \"after\")\nraise KeyError(\"k\")\n",
    )
}
