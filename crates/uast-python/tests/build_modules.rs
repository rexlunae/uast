//! The standard library modules build scripts use, answering as CPython
//! does (the expectations are CPython's own output) and failing loudly
//! where they stop.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use uast_python::{ScriptEnvironment, ScriptRun, TracedEnvironment};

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

/// What mimetypes answers is the same on every machine because nothing
/// on the machine is asked: a traced run touches no path outside its own
/// directory, though the module has read its table by then.
#[test]
fn mimetypes_touches_nothing_outside_the_scripts_directory() {
    let root = directory("mimetypes-traced");
    std::fs::write(
        root.join("main.py"),
        r#"
import mimetypes
print(mimetypes.inited)
print(mimetypes.guess_type("a.json"), mimetypes.guess_all_extensions("text/html"))
print(mimetypes.inited)
mimetypes.init()
print(mimetypes.guess_extension("image/png"), mimetypes.inited)
"#,
    )
    .unwrap();
    let environment = TracedEnvironment::new(ScriptEnvironment::new(&text(&root)));
    let accesses = environment.accesses();
    let run = ScriptRun::with(environment, "main.py", &[]).unwrap();
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        "False\n('application/json', None) ['.html', '.htm']\nTrue\n.png True\n"
    );
    let accesses = accesses.borrow();
    let inside = |path: &String| Path::new(path).starts_with(&root);
    assert_eq!(
        accesses.read.iter().collect::<Vec<_>>(),
        [&text(&root.join("main.py"))],
        "{accesses:?}"
    );
    assert!(accesses.listed.iter().all(inside), "{accesses:?}");
    assert!(accesses.probed.iter().all(inside), "{accesses:?}");
    assert!(accesses.written.is_empty(), "{accesses:?}");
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
print(list(csv.reader(io.StringIO('plain,"a,b","q""q","line\nbreak",\r\n'))))
try:
    csv.Sniffer()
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
            "[['plain', 'a,b', 'q\"q', 'line\\nbreak', '']]\n",
            "NotImplementedError csv.Sniffer is not implemented here\n",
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

/// A dialect's parameters are checked one by one as CPython checks them:
/// one that is not given takes its default, and one given as None is a
/// value like any other. (The expectations are CPython 3.13's output.)
#[test]
fn csv_checks_a_dialects_parameters_as_cpython_does() {
    let run = run(
        "csv-parameters",
        r##"
import csv, io
def t(label, f):
    try:
        print(label, "->", repr(f()))
    except BaseException as e:
        print(label, "!!", type(e).__name__, e)
def w(rows, **kw):
    s = io.StringIO()
    wr = csv.writer(s, **kw)
    for r in rows:
        wr.writerow(r)
    return s.getvalue()

t("delimiter None", lambda: w([["a"]], delimiter=None))
t("delimiter int", lambda: w([["a"]], delimiter=5))
t("delimiter two", lambda: w([["a"]], delimiter=",,"))
t("delimiter empty", lambda: w([["a"]], delimiter=""))
t("quotechar int", lambda: w([["a"]], quotechar=5))
t("quotechar two", lambda: w([["a"]], quotechar="''"))
t("escapechar None", lambda: w([["a"]], escapechar=None))
t("escapechar int", lambda: w([["a"]], escapechar=5))
t("escapechar two", lambda: w([["a"]], escapechar="ab"))
t("lineterminator None", lambda: w([["a"]], lineterminator=None))
t("lineterminator int", lambda: w([["a"]], lineterminator=5))
t("lineterminator empty", lambda: w([["a", "b"]], lineterminator=""))
t("quoting None", lambda: w([["a"]], quoting=None))
t("quoting str", lambda: w([["a"]], quoting="1"))
t("quoting bool", lambda: w([["a"]], quoting=True))
t("quoting 9", lambda: w([["a"]], quoting=9))
t("quoting -1", lambda: w([["a"]], quoting=-1))
t("doublequote None", lambda: w([['a"b']], doublequote=None, escapechar="\\"))
t("doublequote 0", lambda: w([['a"b']], doublequote=0, escapechar="\\"))
t("doublequote str", lambda: w([['a"b']], doublequote="yes"))
t("skipinitialspace None", lambda: w([[" a"]], skipinitialspace=None))
t("strict None", lambda: w([["a"]], strict=None))
t("first wrong is named", lambda: w([["a"]], delimiter=5, quoting="x"))
t("quoting before lineterminator", lambda: w([["a"]], lineterminator=None, quoting="x"))
t("quoting before quotechar", lambda: w([["a"]], quoting=9, quotechar=None))
t("delimiter is quotechar", lambda: w([["a"]], delimiter='"'))
t("escapechar is quotechar", lambda: w([["a"]], escapechar='"'))
t("delimiter is escapechar", lambda: w([["a"]], escapechar=","))
t("delimiter newline", lambda: w([["a"]], delimiter="\n"))
t("delimiter return", lambda: w([["a"]], delimiter="\r"))
t("quotechar newline", lambda: w([["a"]], quotechar="\n"))
t("space delimiter, spaces skipped", lambda: w([["a"]], delimiter=" ", skipinitialspace=True))
t("space quotechar, spaces skipped", lambda: w([["a"]], quotechar=" ", skipinitialspace=True))
t("space quotechar", lambda: w([["a b"]], quotechar=" "))
t("space escapechar, spaces skipped", lambda: w([["a"]], escapechar=" ", skipinitialspace=True))
t("delimiter in lineterminator", lambda: w([["a"]], delimiter="x", lineterminator="xy"))
t("quotechar in lineterminator", lambda: w([["a"]], quotechar="y", lineterminator="xy"))
t("escapechar in lineterminator", lambda: w([["a"]], escapechar="y", lineterminator="xy"))
class Unfinished(csv.Dialect):
    delimiter = ","; lineterminator = "\n"; quotechar = '"'; doublequote = True; skipinitialspace = False
t("Dialect without quoting", lambda: Unfinished())
class Semicolons(csv.Dialect):
    delimiter = ";"; lineterminator = "\n"; quotechar = '"'; doublequote = True; skipinitialspace = False; quoting = csv.QUOTE_MINIMAL
t("Dialect", lambda: (Semicolons()._valid, w([["a;b", "c"]], dialect=Semicolons), w([["a;b", "c"]], dialect=Semicolons())))
t("Dialect itself", lambda: csv.Dialect())
class OnlyDelimiter:
    delimiter = ";"
t("a class with one parameter", lambda: w([["a", "b,c"]], dialect=OnlyDelimiter))
t("unknown dialect", lambda: w([["a"]], dialect="nope"))
t("register a bad dialect", lambda: csv.register_dialect("bad", delimiter=None))
"##,
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r##"delimiter None !! TypeError "delimiter" must be string, not NoneType
delimiter int !! TypeError "delimiter" must be string, not int
delimiter two !! TypeError "delimiter" must be a 1-character string
delimiter empty !! TypeError "delimiter" must be a 1-character string
quotechar int !! TypeError "quotechar" must be string or None, not int
quotechar two !! TypeError "quotechar" must be a 1-character string
escapechar None -> 'a\r\n'
escapechar int !! TypeError "escapechar" must be string or None, not int
escapechar two !! TypeError "escapechar" must be a 1-character string
lineterminator None !! TypeError lineterminator must be set
lineterminator int !! TypeError "lineterminator" must be a string
lineterminator empty -> 'a,b'
quoting None !! TypeError "quoting" must be an integer
quoting str !! TypeError "quoting" must be an integer
quoting bool !! TypeError "quoting" must be an integer
quoting 9 !! TypeError bad "quoting" value
quoting -1 !! TypeError bad "quoting" value
doublequote None -> 'a\\"b\r\n'
doublequote 0 -> 'a\\"b\r\n'
doublequote str -> '"a""b"\r\n'
skipinitialspace None -> ' a\r\n'
strict None -> 'a\r\n'
first wrong is named !! TypeError "delimiter" must be string, not int
quoting before lineterminator !! TypeError "quoting" must be an integer
quoting before quotechar !! TypeError bad "quoting" value
delimiter is quotechar !! ValueError bad delimiter or quotechar value
escapechar is quotechar !! ValueError bad escapechar or quotechar value
delimiter is escapechar !! ValueError bad delimiter or escapechar value
delimiter newline !! ValueError bad delimiter value
delimiter return !! ValueError bad delimiter value
quotechar newline !! ValueError bad quotechar value
space delimiter, spaces skipped -> 'a\r\n'
space quotechar, spaces skipped !! ValueError bad quotechar value
space quotechar -> ' a  b \r\n'
space escapechar, spaces skipped !! ValueError bad escapechar value
delimiter in lineterminator !! ValueError bad delimiter or lineterminator value
quotechar in lineterminator !! ValueError bad quotechar or lineterminator value
escapechar in lineterminator !! ValueError bad escapechar or lineterminator value
Dialect without quoting !! Error "quoting" must be an integer
Dialect -> (True, '"a;b";c\n', '"a;b";c\n')
Dialect itself !! Error "delimiter" must be string, not NoneType
a class with one parameter -> 'a;b,c\r\n'
unknown dialect !! Error unknown dialect
register a bad dialect !! TypeError "delimiter" must be string, not NoneType
"##
    );
}

/// With no quote character and no word on quoting nothing is quoted;
/// leading spaces are not quoted for `skipinitialspace`, only an empty
/// field where spaces delimit and are skipped.
#[test]
fn csv_quotes_only_what_cpython_quotes() {
    let run = run(
        "csv-quoting",
        r##"
import csv, io
def t(label, f):
    try:
        print(label, "->", repr(f()))
    except BaseException as e:
        print(label, "!!", type(e).__name__, e)
def w(rows, **kw):
    s = io.StringIO()
    wr = csv.writer(s, **kw)
    for r in rows:
        wr.writerow(r)
    return s.getvalue()

t("quotechar None", lambda: w([["alpha"]], quotechar=None, escapechar="\\"))
t("quotechar None, escaping", lambda: w([["al,pha", 'q"q']], quotechar=None, escapechar="\\"))
t("quotechar None, nothing to escape with", lambda: w([["al,pha"]], quotechar=None))
t("quotechar None, dialect None", lambda: w([["alpha"]], dialect=None, quotechar=None))
t("quotechar None, dialect excel", lambda: w([["alpha"]], dialect="excel", quotechar=None))
t("quotechar None, quoting asked for", lambda: w([["alpha"]], quotechar=None, quoting=csv.QUOTE_MINIMAL))
t("quotechar None, QUOTE_NONE", lambda: w([["alpha"]], quotechar=None, quoting=csv.QUOTE_NONE))
class NoQuotes:
    quotechar = None
t("a class with quotechar None", lambda: w([["a", "b"]], dialect=NoQuotes))
class NoQuotesButQuoting:
    quotechar = None; quoting = csv.QUOTE_MINIMAL
t("a class with quotechar None and quoting", lambda: w([["a", "b"]], dialect=NoQuotesButQuoting))
t("leading spaces", lambda: w([[" a", "b c", " "]], skipinitialspace=True))
t("leading spaces, QUOTE_NONE", lambda: w([[" a", "b"]], skipinitialspace=True, quoting=csv.QUOTE_NONE))
t("leading spaces kept", lambda: w([[" a", "b"]]))
t("space delimiter", lambda: w([[" a", "b"]], skipinitialspace=True, delimiter=" "))
rows = [["", ""], [None, None], [""], [None], ["a", "", "b"]]
t("empty fields between spaces", lambda: w(rows, skipinitialspace=True, delimiter=" "))
t("empty fields between spaces, spaces kept", lambda: w(rows, delimiter=" "))
t("empty field, QUOTE_NONE", lambda: w([["a", ""]], skipinitialspace=True, delimiter=" ", quoting=csv.QUOTE_NONE))
t("None, QUOTE_STRINGS", lambda: w([["a", None]], skipinitialspace=True, delimiter=" ", quoting=csv.QUOTE_STRINGS))
t("None, QUOTE_NOTNULL", lambda: w([["a", None]], skipinitialspace=True, delimiter=" ", quoting=csv.QUOTE_NOTNULL))
t("empty field, QUOTE_STRINGS", lambda: w([["a", ""]], skipinitialspace=True, delimiter=" ", quoting=csv.QUOTE_STRINGS))
t("empty fields, QUOTE_ALL", lambda: w([["a", "", None]], skipinitialspace=True, delimiter=" ", quoting=csv.QUOTE_ALL))
t("excel", lambda: w([["a,b", 'c"d', "e\nf", 1, None, ""]], dialect="excel"))
t("excel-tab", lambda: w([["a\tb", "c"]], dialect="excel-tab"))
t("unix", lambda: w([["a", 1, None]], dialect="unix"))
def registered():
    csv.register_dialect("bars", delimiter="|", quotechar=None)
    d = csv.get_dialect("bars")
    told = (d.delimiter, d.quotechar, d.quoting, d.lineterminator, d.doublequote, d.skipinitialspace, d.strict, d.escapechar)
    written = w([["a|b", "c"]], dialect="bars", escapechar="\\")
    csv.unregister_dialect("bars")
    return told, written
t("registered without a dialect", registered)
def registered_over():
    csv.register_dialect("colons", "unix", delimiter=":")
    d = csv.get_dialect("colons")
    told = (d.delimiter, d.quotechar, d.quoting, d.lineterminator)
    written = w([["a:b", "c"]], dialect="colons"), w([["a:b", "c"]], dialect=d, quoting=csv.QUOTE_MINIMAL)
    csv.unregister_dialect("colons")
    return told, written
t("registered over unix", registered_over)
def dict_writer(**kw):
    s = io.StringIO()
    d = csv.DictWriter(s, ["a", "b"], **kw)
    d.writeheader()
    d.writerow({"a": 1, "b": "x,y"})
    return s.getvalue()
t("DictWriter", dict_writer)
t("DictWriter, quotechar None", lambda: dict_writer(quotechar=None))
t("DictWriter, no quoting", lambda: dict_writer(quotechar=None, quoting=csv.QUOTE_NONE, escapechar="\\"))
t("doublequote False", lambda: w([['a"b']], doublequote=False))
t("doublequote False, escaping", lambda: w([['a"b', "c\\d"]], doublequote=False, escapechar="\\"))
"##,
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r##"quotechar None -> 'alpha\r\n'
quotechar None, escaping -> 'al\\,pha,q"q\r\n'
quotechar None, nothing to escape with !! Error need to escape, but no escapechar set
quotechar None, dialect None -> 'alpha\r\n'
quotechar None, dialect excel !! TypeError quotechar must be set if quoting enabled
quotechar None, quoting asked for !! TypeError quotechar must be set if quoting enabled
quotechar None, QUOTE_NONE -> 'alpha\r\n'
a class with quotechar None -> 'a,b\r\n'
a class with quotechar None and quoting !! TypeError quotechar must be set if quoting enabled
leading spaces -> ' a,b c, \r\n'
leading spaces, QUOTE_NONE -> ' a,b\r\n'
leading spaces kept -> ' a,b\r\n'
space delimiter -> '" a" b\r\n'
empty fields between spaces -> '"" ""\r\n"" ""\r\n""\r\n""\r\na "" b\r\n'
empty fields between spaces, spaces kept -> ' \r\n \r\n""\r\n""\r\na  b\r\n'
empty field, QUOTE_NONE !! Error empty field must be quoted if delimiter is a space and skipinitialspace is true
None, QUOTE_STRINGS !! Error empty field must be quoted if delimiter is a space and skipinitialspace is true
None, QUOTE_NOTNULL !! Error empty field must be quoted if delimiter is a space and skipinitialspace is true
empty field, QUOTE_STRINGS -> '"a" ""\r\n'
empty fields, QUOTE_ALL -> '"a" "" ""\r\n'
excel -> '"a,b","c""d","e\nf",1,,\r\n'
excel-tab -> '"a\tb"\tc\r\n'
unix -> '"a","1",""\n'
registered without a dialect -> (('|', None, 3, '\r\n', True, False, False, None), 'a\\|b|c\r\n')
registered over unix -> ((':', '"', 1, '\n'), ('"a:b":"c"\n', '"a:b":c\n'))
DictWriter -> 'a,b\r\n1,"x,y"\r\n'
DictWriter, quotechar None !! TypeError quotechar must be set if quoting enabled
DictWriter, no quoting -> 'a,b\r\n1,x\\,y\r\n'
doublequote False !! Error need to escape, but no escapechar set
doublequote False, escaping -> 'a\\"b,c\\\\d\r\n'
"##
    );
}

/// An array is its items' bytes wherever bytes are wanted (`bytes()`, a
/// binary file, after other bytes), and `fromfile` keeps whole items
/// only, leaving the array alone when the count or the bytes are wrong.
#[test]
fn arrays_are_their_bytes_and_read_whole_items_from_files() {
    let run = run(
        "array-bytes",
        r##"
import array, io
def t(label, f):
    try:
        print(label, "->", repr(f()))
    except BaseException as e:
        print(label, "!!", type(e).__name__, e)
def fromfile(data, n):
    a = array.array('h', [9])
    try:
        a.fromfile(io.BytesIO(data), n)
        return "read", a.tolist()
    except BaseException as e:
        return type(e).__name__, str(e), a.tolist()
t("whole items", lambda: fromfile(b'\x01\x00\x02\x00', 2))
t("more than asked", lambda: fromfile(b'\x01\x00\x02\x00\x03\x00', 2))
t("none asked", lambda: fromfile(b'\x01\x00', 0))
t("too few, whole items", lambda: fromfile(b'\x01\x00', 2))
t("nothing to read", lambda: fromfile(b'', 2))
t("part of an item", lambda: fromfile(b'\x01\x00\x02', 2))
t("negative count", lambda: fromfile(b'\x01\x00\x02\x00', -1))
class Text:
    def read(self, n):
        return "abcd"
def from_text():
    a = array.array('h', [9])
    try:
        a.fromfile(Text(), 2)
    except BaseException as e:
        return type(e).__name__, str(e), a.tolist()
t("text read", from_text)
t("bytes of ints", lambda: bytes(array.array('i', [1, 2])))
t("bytes of floats", lambda: bytes(array.array('f', [1.5, -2.0])))
t("bytes of doubles", lambda: bytes(array.array('d', [1.5])))
t("bytes of bytes", lambda: bytes(array.array('B', [1, 255])))
t("bytes of large shorts", lambda: bytes(array.array('H', [65535, 256])))
t("bytes of nothing", lambda: bytes(array.array('i')))
t("bytes are tobytes", lambda: all(bytes(array.array(c, [1, 2, 3])) == array.array(c, [1, 2, 3]).tobytes() for c in "bBhHiIlLqQfd"))
t("bytes of a bytearray", lambda: bytes(bytearray(b"ab")))
t("bytes of a list", lambda: bytes([1, 2, 255]))
t("bytes of a list too large", lambda: bytes([256]))
t("bytearray", lambda: bytearray(array.array('h', [1, 2])))
t("joined", lambda: b"-".join([array.array('h', [1]), array.array('B', [7])]))
t("after bytes", lambda: b"x" + array.array('h', [1]))
t("after a bytearray", lambda: bytearray(b"x") + array.array('h', [1]))
t("before bytes", lambda: array.array('h', [1]) + b"x")
def in_memory(v):
    b = io.BytesIO()
    n = b.write(v)
    return n, b.getvalue()
def in_a_file(v):
    with open("out.bin", "wb") as f:
        n = f.write(v)
    with open("out.bin", "rb") as f:
        return n, f.read()
def lines(v):
    with open("lines.bin", "wb") as f:
        f.writelines(v)
    with open("lines.bin", "rb") as f:
        return f.read()
t("written in memory", lambda: in_memory(array.array('h', [1, 2])))
t("a bytearray written in memory", lambda: in_memory(bytearray(b"ab")))
t("a list written in memory", lambda: in_memory([1, 2]))
t("written to a file", lambda: in_a_file(array.array('h', [1, 2])))
t("a bytearray written to a file", lambda: in_a_file(bytearray(b"ab")))
t("a list written to a file", lambda: in_a_file([1, 2]))
t("written as lines", lambda: lines([b"a", bytearray(b"b"), array.array('h', [1])]))
"##,
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r##"whole items -> ('read', [9, 1, 2])
more than asked -> ('read', [9, 1, 2])
none asked -> ('read', [9])
too few, whole items -> ('EOFError', "read() didn't return enough bytes", [9, 1])
nothing to read -> ('EOFError', "read() didn't return enough bytes", [9])
part of an item -> ('ValueError', 'bytes length not a multiple of item size', [9])
negative count -> ('ValueError', 'negative count', [9])
text read -> ('TypeError', "read() didn't return bytes", [9])
bytes of ints -> b'\x01\x00\x00\x00\x02\x00\x00\x00'
bytes of floats -> b'\x00\x00\xc0?\x00\x00\x00\xc0'
bytes of doubles -> b'\x00\x00\x00\x00\x00\x00\xf8?'
bytes of bytes -> b'\x01\xff'
bytes of large shorts -> b'\xff\xff\x00\x01'
bytes of nothing -> b''
bytes are tobytes -> True
bytes of a bytearray -> b'ab'
bytes of a list -> b'\x01\x02\xff'
bytes of a list too large !! ValueError bytes must be in range(0, 256)
bytearray -> bytearray(b'\x01\x00\x02\x00')
joined -> b'\x01\x00-\x07'
after bytes -> b'x\x01\x00'
after a bytearray -> bytearray(b'x\x01\x00')
before bytes !! TypeError can only append array (not "bytes") to array
written in memory -> (4, b'\x01\x00\x02\x00')
a bytearray written in memory -> (2, b'ab')
a list written in memory !! TypeError a bytes-like object is required, not 'list'
written to a file -> (4, b'\x01\x00\x02\x00')
a bytearray written to a file -> (2, b'ab')
a list written to a file !! TypeError a bytes-like object is required, not 'list'
written as lines -> b'ab\x01\x00'
"##
    );
}

/// A function that raises is reported where standard error can be
/// written; where it cannot (closed, or None), the report is dropped and
/// the functions registered before it still run.
#[test]
fn exit_functions_run_though_the_report_of_one_cannot_be_written() {
    let closed = run(
        "atexit-closed",
        r##"
import atexit, sys
def cleanup():
    print("cleanup ran")
def broken():
    raise ValueError("boom")
def closer():
    print("closing standard error")
    sys.stderr.close()
atexit.register(cleanup)
atexit.register(broken)
atexit.register(closer)
print("program")
sys.exit(4)
"##,
    );
    assert_eq!(
        closed.stdout,
        r##"program
closing standard error
cleanup ran
"##
    );
    assert_eq!(closed.stderr, "");
    assert_eq!(closed.status, 4);
    let gone = run(
        "atexit-none",
        r##"
import atexit, sys
def cleanup():
    print("cleanup ran")
def broken():
    raise ValueError("boom")
def gone():
    sys.stderr = None
atexit.register(cleanup)
atexit.register(broken)
atexit.register(gone)
print("program")
"##,
    );
    assert_eq!(
        gone.stdout,
        r##"program
cleanup ran
"##
    );
    assert_eq!(gone.stderr, "");
    assert_eq!(gone.status, 0);
}

/// `bytes()` takes an encoding and an error handler with text only, and
/// text only with an encoding; both are strings wherever they are given.
/// A closed stream of bytes refuses bytes, and refuses lines before it
/// looks at one, but says first that what it was given is not bytes.
#[test]
fn bytes_take_an_encoding_with_text_only_and_closed_streams_refuse_them() {
    let run = run(
        "bytes-constructor",
        r##"
import array, io
def t(label, f):
    try:
        print(label, "->", repr(f()))
    except BaseException as e:
        print(label, "!!", type(e).__name__, e)
a = array.array('i', [1])
class Says:
    def __bytes__(self):
        return b"zz"
class Name(str):
    pass
class Both(str):
    def __bytes__(self):
        return b"both"
t("nothing", lambda: bytes())
t("an array", lambda: bytes(a))
t("an array, encoding named", lambda: bytes(a, encoding='utf-8'))
t("an array, encoding", lambda: bytes(a, 'utf-8'))
t("an array, errors named", lambda: bytes(a, errors='strict'))
t("an array, both", lambda: bytes(a, 'utf-8', 'strict'))
t("bytes, encoding", lambda: bytes(b'x', 'utf-8'))
t("a bytearray, encoding", lambda: bytes(bytearray(b'q'), 'utf-8'))
t("a count, encoding", lambda: bytes(3, 'utf-8'))
t("a count, errors", lambda: bytes(3, errors='x'))
t("a negative count, encoding", lambda: bytes(-1, 'utf-8'))
t("a negative count", lambda: bytes(-1))
t("a list, encoding", lambda: bytes([1], 'ascii'))
t("a list, errors", lambda: bytes([1], errors='x'))
t("only an encoding", lambda: bytes(encoding='utf-8'))
t("only errors", lambda: bytes(errors='x'))
t("only both", lambda: bytes(encoding='utf-8', errors='x'))
t("its own bytes", lambda: bytes(Says()))
t("its own bytes, encoding", lambda: bytes(Says(), encoding='ascii'))
t("its own bytes, errors", lambda: bytes(Says(), errors='x'))
t("text", lambda: bytes('s'))
t("text, errors", lambda: bytes('s', errors='x'))
t("text, encoding", lambda: bytes('\xe9', 'utf-8'))
t("text, encoding named", lambda: bytes('\xe9', encoding='latin-1'))
t("text, both", lambda: bytes('\xe9', 'ascii', 'replace'))
t("text, both named", lambda: bytes('\xe9', encoding='ascii', errors='ignore'))
t("text, unknown encoding", lambda: bytes('s', 'no-such-encoding'))
t("text, encoding None", lambda: bytes('s', None))
t("text, encoding a number", lambda: bytes('s', 5))
t("text, errors None", lambda: bytes('s', 'utf-8', None))
t("text, errors a list", lambda: bytes('s', 'utf-8', []))
t("bytes, encoding None", lambda: bytes(b'x', None))
t("bytes, encoding named None", lambda: bytes(b'x', encoding=None))
t("bytes, errors None", lambda: bytes(b'x', errors=None))
t("source named", lambda: bytes(source=b'x'))
t("source and encoding named", lambda: bytes(source='s', encoding='ascii'))
t("a str subclass", lambda: bytes(Name('s')))
t("a str subclass, encoding", lambda: bytes(Name('s'), 'ascii'))
t("a str subclass, errors", lambda: bytes(Name('s'), errors='x'))
t("a str subclass with bytes", lambda: bytes(Both('s')))
t("a str subclass with bytes, encoding", lambda: bytes(Both('s'), 'ascii'))
t("encoding a str subclass", lambda: bytes('s', Name('ascii')))
closed = io.BytesIO()
closed.close()
t("closed, bytes", lambda: closed.write(b'x'))
t("closed, an array", lambda: closed.write(a))
t("closed, a bytearray", lambda: closed.write(bytearray(b'q')))
t("closed, a list", lambda: closed.write([]))
t("closed, text", lambda: closed.write('s'))
t("closed, lines", lambda: closed.writelines([b'x']))
t("closed, no lines", lambda: closed.writelines([]))
t("closed, a line that is a list", lambda: closed.writelines([[]]))
t("closed, lines not iterable", lambda: closed.writelines(5))
opened = io.BytesIO()
t("open, a list", lambda: opened.write([]))
t("open, text", lambda: opened.write('s'))
t("open, None", lambda: opened.write(None))
t("open, a line that is a list", lambda: opened.writelines([b'a', []]))
t("open, lines", lambda: (opened.writelines([b'b', a, bytearray(b'c')]), opened.getvalue()))
"##,
    );
    assert_eq!(run.stderr, "");
    assert_eq!(
        run.stdout,
        r##"nothing -> b''
an array -> b'\x01\x00\x00\x00'
an array, encoding named !! TypeError encoding without a string argument
an array, encoding !! TypeError encoding without a string argument
an array, errors named !! TypeError errors without a string argument
an array, both !! TypeError encoding without a string argument
bytes, encoding !! TypeError encoding without a string argument
a bytearray, encoding !! TypeError encoding without a string argument
a count, encoding !! TypeError encoding without a string argument
a count, errors !! TypeError errors without a string argument
a negative count, encoding !! TypeError encoding without a string argument
a negative count !! ValueError negative count
a list, encoding !! TypeError encoding without a string argument
a list, errors !! TypeError errors without a string argument
only an encoding !! TypeError encoding without a string argument
only errors !! TypeError errors without a string argument
only both !! TypeError encoding without a string argument
its own bytes -> b'zz'
its own bytes, encoding !! TypeError encoding without a string argument
its own bytes, errors !! TypeError errors without a string argument
text !! TypeError string argument without an encoding
text, errors !! TypeError string argument without an encoding
text, encoding -> b'\xc3\xa9'
text, encoding named -> b'\xe9'
text, both -> b'?'
text, both named -> b''
text, unknown encoding !! LookupError unknown encoding: no-such-encoding
text, encoding None !! TypeError bytes() argument 'encoding' must be str, not None
text, encoding a number !! TypeError bytes() argument 'encoding' must be str, not int
text, errors None !! TypeError bytes() argument 'errors' must be str, not None
text, errors a list !! TypeError bytes() argument 'errors' must be str, not list
bytes, encoding None !! TypeError bytes() argument 'encoding' must be str, not None
bytes, encoding named None !! TypeError bytes() argument 'encoding' must be str, not None
bytes, errors None !! TypeError bytes() argument 'errors' must be str, not None
source named -> b'x'
source and encoding named -> b's'
a str subclass !! TypeError string argument without an encoding
a str subclass, encoding -> b's'
a str subclass, errors !! TypeError string argument without an encoding
a str subclass with bytes -> b'both'
a str subclass with bytes, encoding -> b's'
encoding a str subclass -> b's'
closed, bytes !! ValueError I/O operation on closed file.
closed, an array !! ValueError I/O operation on closed file.
closed, a bytearray !! ValueError I/O operation on closed file.
closed, a list !! TypeError a bytes-like object is required, not 'list'
closed, text !! TypeError a bytes-like object is required, not 'str'
closed, lines !! ValueError I/O operation on closed file.
closed, no lines !! ValueError I/O operation on closed file.
closed, a line that is a list !! ValueError I/O operation on closed file.
closed, lines not iterable !! ValueError I/O operation on closed file.
open, a list !! TypeError a bytes-like object is required, not 'list'
open, text !! TypeError a bytes-like object is required, not 'str'
open, None !! TypeError a bytes-like object is required, not 'NoneType'
open, a line that is a list !! TypeError a bytes-like object is required, not 'list'
open, lines -> (None, b'ab\x01\x00\x00\x00c')
"##
    );
}
