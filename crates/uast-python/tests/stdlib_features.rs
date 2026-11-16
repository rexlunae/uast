//! Python features and standard modules grit and other Chromium build
//! scripts use, against what CPython prints.

mod common;
use common::run;

#[test]
fn match_statements_match_cpython() {
    let out = run(r##"class Pt:
    __match_args__ = ("x", "y")
    def __init__(self, x, y): self.x, self.y = x, y
    def __repr__(self): return f"Pt(x={self.x}, y={self.y})"
def f(v):
    match v:
        case None: return 'none'
        case True: return 'true'
        case 0 | 1: return 'small'
        case -5: return 'neg5'
        case "hi": return 'str hi'
        case str(s) if len(s) > 3: return 'long str ' + s
        case str(): return 'str'
        case [x]: return f'one {x}'
        case [x, y, *rest] if rest: return f'many {x} {y} {rest}'
        case (a, b): return f'pair {a} {b}'
        case {'k': val, **others}: return f'map {val} {others}'
        case {}: return 'empty-ish map'
        case Pt(x=0, y=yy): return f'on axis {yy}'
        case Pt(a, b) as p: return f'pt {a} {b} {p}'
        case int(n) | float(n): return f'num {n}'
        case _: return 'other'
for v in [None, True, 0, 1, -5, 'hi', 'hello', 'ab', [7], [1, 2, 3], (1, 2), {'k': 1, 'z': 2}, {'q': 1}, Pt(0, 4), Pt(2, 3), 42, 2.5, object]:
    print(repr(v) if v is not object else 'object', '->', f(v))
match 1, 2:
    case a, b: print('tuple subject', a, b)
"##);
    assert_eq!(
        out,
        r##"None -> none
True -> true
0 -> small
1 -> small
-5 -> neg5
'hi' -> str hi
'hello' -> long str hello
'ab' -> str
[7] -> one 7
[1, 2, 3] -> many 1 2 [3]
(1, 2) -> pair 1 2
{'k': 1, 'z': 2} -> map 1 {'z': 2}
{'q': 1} -> empty-ish map
Pt(x=0, y=4) -> on axis 4
Pt(x=2, y=3) -> pt 2 3 Pt(x=2, y=3)
42 -> num 42
2.5 -> num 2.5
object -> other
tuple subject 1 2
"##
    );
}

#[test]
fn bytearray_matches_cpython() {
    let out = run(r##"b = bytearray(b'abc')
b.append(100); b += b'ef'; b[0] = 65
print(b, len(b), b[1], b[1:3], bytes(b), b == b'Abcdef', isinstance(b, bytearray), isinstance(b'x', bytearray))
print(b.decode(), b.upper(), b'xy' + b, b.hex(), list(b)[:2], 99 in b)
del b[0]; b.extend([1, 2]); print(b, bytearray(3), bytearray('hi', 'ascii'))
try:
    b.append(300)
except ValueError as e:
    print('VE', e)
print(isinstance(b, (bytes, bytearray)))
print(b'abc'.translate(bytes.maketrans(b'ab', b'xy'), b'c'), bytearray(b'a b').split())
"##);
    assert_eq!(
        out,
        r##"bytearray(b'Abcdef') 6 98 bytearray(b'bc') b'Abcdef' True True False
Abcdef bytearray(b'ABCDEF') b'xyAbcdef' 416263646566 [65, 98] True
bytearray(b'bcdef\x01\x02') bytearray(b'\x00\x00\x00') bytearray(b'hi')
VE byte must be in range(0, 256)
True
b'xy' [bytearray(b'a'), bytearray(b'b')]
"##
    );
}

#[test]
fn ast_parse_walk_and_compile() {
    let out = run(r##"import ast
t = ast.parse('is_linux and not (is_win or os == "mac") and f(x, k=1)[0] < 3', mode='eval')
print(sorted({n.id for n in ast.walk(t) if isinstance(n, ast.Name)}))
print(eval(compile(t, '<string>', 'eval'), {'is_linux': True, 'is_win': False, 'os': 'linux', 'f': lambda x, k: [k], 'x': 0}))
print(ast.literal_eval("{'a': [1, 2.5, None, (True,)]}"))
"##);
    assert_eq!(
        out,
        r##"['f', 'is_linux', 'is_win', 'os', 'x']
True
{'a': [1, 2.5, None, (True,)]}
"##
    );
}

#[test]
fn ordered_dict_and_json_hooks() {
    let out = run(r##"from collections import OrderedDict as O
d = O([("b",1),("a",2)]); d["c"]=3; d.move_to_end("b"); print(d, d.popitem(), d.popitem(last=False), d, isinstance(d, dict), O(), d == {"a":2} if False else len(d))
import json; print(json.loads("{\"x\": 1, \"y\": 2}", object_pairs_hook=O))
"##);
    assert_eq!(
        out,
        r##"OrderedDict({'c': 3}) ('b', 1) ('a', 2) OrderedDict({'c': 3}) True OrderedDict() 1
OrderedDict({'x': 1, 'y': 2})
"##
    );
}

#[test]
fn regex_numbered_and_named_groups() {
    let out = run(r##"import re
p = re.compile(r'<a href=(?P<quote>")(?P<filename>[^"\']*)\1>(x)\3?')
m = p.search('<a href="foo.css">xx')
print(m.group('filename'), m.groups(), m.groupdict(), p.groups, p.groupindex)
print(re.sub(r'(?P<w>\w)(\d)\2', r'[\1]', 'a11 b22 c3'))
"##);
    assert_eq!(
        out,
        r##"foo.css ('"', 'foo.css', 'x') {'quote': '"', 'filename': 'foo.css'} 3 {'quote': 1, 'filename': 2}
[a] [b] c3
"##
    );
}

#[test]
fn a_class_of_invalid_codepoints_compiles_without_its_surrogates() {
    // html5lib's `invalid_unicode_re`: every codepoint that is not
    // allowed in HTML, with the surrogates a Python string can hold but
    // a Rust one cannot. A string here cannot hold a lone surrogate (an
    // escape naming one is a SyntaxError, which html5lib checks for), so
    // the surrogates reach the pattern as the regex's own escapes.
    let out = run(r##"import re
p = re.compile(r"[\u0001-\u0008\u000B\u000E-\u001F\u007F-\u009F\uFDD0-\uFDEF\uFFFE\uFFFF\U0001FFFE\U0001FFFF\U0002FFFE\U0002FFFF\U0003FFFE\U0003FFFF\U0004FFFE\U0004FFFF\U0005FFFE\U0005FFFF\U0006FFFE\U0006FFFF\U0007FFFE\U0007FFFF\U0008FFFE\U0008FFFF\U0009FFFE\U0009FFFF\U000AFFFE\U000AFFFF\U000BFFFE\U000BFFFF\U000CFFFE\U000CFFFF\U000DFFFE\U000DFFFF\U000EFFFE\U000EFFFF\U000FFFFE\U000FFFFF\U0010FFFE\U0010FFFF\uD800-\uDFFF]")
print(bool(p.search("a")), bool(p.search("\x01")), bool(p.search("\ufffe")), bool(p.search("\U0001fffe")))
"##);
    assert_eq!(out, "False True True True\n");
}

#[test]
fn os_error_fields() {
    let out = run(r##"import os, errno
try:
    os.makedirs('/work')
except OSError as e:
    print(type(e).__name__, e.errno == errno.EEXIST, e.strerror, e.filename)
e = OSError(2, 'nope', 'f.txt'); print(e.errno, e.strerror, e.filename, str(e))
e = OSError('x'); print(e.errno, e.args)
try:
    open('/nonexistent/x')
except FileNotFoundError as e:
    print(e.errno, e.filename, str(e))
"##);
    assert_eq!(
        out,
        r##"FileExistsError True File exists /work
2 nope f.txt [Errno 2] nope: 'f.txt'
None ('x',)
2 /nonexistent/x [Errno 2] No such file or directory: '/nonexistent/x'
"##
    );
}

#[test]
fn dataclasses_run_unchanged() {
    let out = run(
        r##"from dataclasses import dataclass, field, asdict, replace, fields
@dataclass
class P:
    x: int
    y: int = 0
    tags: list = field(default_factory=list)
p = P(1, 2)
print(p, p == P(1, 2), asdict(p), replace(p, y=5), [f.name for f in fields(p)])
@dataclass(frozen=True, order=True)
class Q:
    a: str
    b: int = 3
print(Q('x') < Q('y'), hash(Q('x')) == hash(Q('x')), Q('z'))
"##,
    );
    assert_eq!(
        out,
        r##"P(x=1, y=2, tags=[]) True {'x': 1, 'y': 2, 'tags': []} P(x=1, y=5, tags=[]) ['x', 'y', 'tags']
True True Q(a='z', b=3)
"##
    );
}
