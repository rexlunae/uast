//! Generators and the library built on them: contextlib, itertools,
//! zipfile, exec, and the rest the mojom generator needs.

mod common;
use common::run;

#[test]
fn generators_resume_send_throw_and_close() {
    let out = run(r##"
log = []
def counter(n):
    i = 0
    while i < n:
        log.append(("give", i))
        got = yield i
        if got is not None:
            i = got
        else:
            i += 1
    return "done"
for x in counter(3):
    log.append(("got", x))
print(log)
g = counter(10)
print(next(g), g.send(7), next(g), next(g, "dflt"), next(g, "dflt"))
try:
    next(g)
except StopIteration as e:
    print("stop", e.value)
def naturals():
    n = 0
    while True:
        yield n
        n += 1
for n in naturals():
    if n > 4:
        break
print(n)
def inner():
    x = yield 1
    yield x
    return "inner-ret"
def outer():
    r = yield from inner()
    yield r
    yield from [7, 8]
o = outer()
print(next(o), o.send("sent"), next(o), list(o))
def guarded():
    try:
        yield 1
        yield 2
    except ValueError as e:
        yield "caught " + str(e)
    finally:
        log.append("finally")
g = guarded()
print(next(g), g.throw(ValueError("boom")))
g.close()
print(log[-1])
def closer():
    try:
        yield 1
    except GeneratorExit:
        log.append("exit")
        raise
c = closer(); next(c); c.close(); print(log[-1])
class It:
    def __iter__(self):
        yield "a"
        yield "b"
print(list(It()), [x for x in It()], iter(It()).__next__())
def rec(n):
    if n:
        yield from rec(n - 1)
    yield n
print(list(rec(50))[-3:])
"##);
    assert_eq!(
        out,
        "[('give', 0), ('got', 0), ('give', 1), ('got', 1), ('give', 2), ('got', 2)]\n0 7 8 9 dflt\nstop None\n5\n1 sent inner-ret [7, 8]\n1 caught boom\nfinally\nexit\n['a', 'b'] ['a', 'b'] a\n[48, 49, 50]\n"
    );
}

#[test]
fn contextlib_on_generators() {
    let out = run(r##"
import contextlib
log = []
@contextlib.contextmanager
def tag(name):
    log.append("open " + name)
    try:
        yield name.upper()
    finally:
        log.append("close " + name)
with tag("a") as t:
    log.append("body " + t)
print(log)
try:
    with tag("b"):
        raise KeyError("k")
except KeyError as e:
    print("propagated", log[-1])
@contextlib.contextmanager
def swallow():
    try:
        yield
    except ValueError:
        log.append("swallowed")
with swallow():
    raise ValueError("v")
print(log[-1])
with contextlib.suppress(KeyError):
    {}["x"]
print("suppressed")
with contextlib.ExitStack() as stack:
    stack.callback(log.append, "cb1")
    stack.enter_context(tag("c"))
    stack.callback(log.append, "cb2")
print(log[-4:])
@tag("d")
def f():
    log.append("in f")
f()
print(log[-3:])
with contextlib.nullcontext(5) as n:
    print(n)
"##);
    assert_eq!(
        out,
        "['open a', 'body A', 'close a']\npropagated close b\nswallowed\nsuppressed\n['open c', 'cb2', 'close c', 'cb1']\n['open d', 'in f', 'close d']\n5\n"
    );
}

#[test]
fn itertools_math_and_copy() {
    let out = run(r##"
import itertools as it
print(list(it.islice(it.count(5, 2), 4)), list(it.islice("abcdefg", 1, 6, 2)))
print(list(it.chain([1], (2, 3))), list(it.chain.from_iterable([[1], [2]])))
print([(k, list(g)) for k, g in it.groupby("aabcc")])
print(list(it.product("ab", repeat=2)), list(it.combinations([1, 2, 3], 2)), len(list(it.permutations(range(4)))))
print(list(it.zip_longest([1, 2], "a", fillvalue=0)), list(it.accumulate([1, 2, 3])), list(it.pairwise([1, 2, 3])))
a, b = it.tee(iter([1, 2, 3]))
print(list(a), list(b), list(it.takewhile(lambda x: x < 3, it.cycle([1, 2, 3]))))
import math
print(math.floor(2.5), math.ceil(2.1), math.sqrt(16), math.log(8, 2), math.gcd(12, 18), math.isclose(0.1+0.2, 0.3), math.prod([2, 3]), math.fsum([1, 2]))
import copy
class P:
    def __init__(self, xs):
        self.xs = xs
p = P([1, [2]])
q = copy.copy(p); r = copy.deepcopy(p)
p.xs[1].append(3)
print(q.xs, r.xs, type(r).__name__, copy.deepcopy({"a": (1, [2])}), copy.copy([1, 2]))
"##);
    assert_eq!(
        out,
        "[5, 7, 9, 11] ['b', 'd', 'f']\n[1, 2, 3] [1, 2]\n[('a', ['a', 'a']), ('b', ['b']), ('c', ['c', 'c'])]\n[('a', 'a'), ('a', 'b'), ('b', 'a'), ('b', 'b')] [(1, 2), (1, 3), (2, 3)] 24\n[(1, 'a'), (2, 0)] [1, 3, 6] [(1, 2), (2, 3)]\n[1, 2, 3] [1, 2, 3] [1, 2]\n2 3 4.0 3.0 6 True 6 3.0\n[1, [2, 3]] [1, [2]] P {'a': (1, [2])} [1, 2]\n"
    );
}

#[test]
fn literal_eval_exec_and_named_tuples() {
    let out = run(r##"
import ast
print(ast.literal_eval("'a\\nb'"), ast.literal_eval("[1, -2, (3,), {'k': None}]"))
try:
    ast.literal_eval("__import__('os')")
except ValueError as e:
    print("refused", e)
ns = {"base": 10}
exec(compile("def f(x):\n    return x + base\ny = f(5)\n", "<tmpl>", "exec"), ns)
print(ns["y"], ns["f"](1), eval("base * 2", ns), eval(compile("1+1", "<e>", "eval")))
import typing as t
class Token(t.NamedTuple):
    lineno: int
    type: str
    value: str = "v"
    def __str__(self):
        return "tok " + self.type
    def test(self, expr):
        return expr == self.type
tok = Token(1, "name")
a, b, c = tok
print(tok, str(tok), tok.test("name"), tok.lineno, tok[1], c, isinstance(tok, tuple), tok._replace(type="x"), tok == (1, "name", "v"))
"##);
    assert_eq!(
        out,
        "a\nb [1, -2, (3,), {'k': None}]\nrefused malformed node or string: call\n15 11 20 2\ntok name tok name True 1 name v True tok x True\n"
    );
}

#[test]
fn generator_expressions_and_text() {
    let out = run(r##"
import itertools
g = (x * 2 for x in itertools.count() if x % 2)
print(next(g), next(g), sum(x for x in range(5)), "".join(c.upper() for c in "ab"), any(x > 3 for x in [1, 5]), list((a, b) for a in "xy" for b in (1, 2)))
print(next(n for n in [None, 3, 4] if n is not None), sorted((v for v in {3, 1, 2}), reverse=True), dict((k, 1) for k in "ab"), tuple(i for i in range(3)))
t = str.maketrans("ab", "xy", "c")
print("abcabd".translate(t), "a-b".translate({ord("-"): "--"}), "Hello World".istitle(), "hello".istitle(), "{a}+{b}".format_map({"a": 1, "b": 2}), "a\tb".isprintable())
print(getattr(str, "translate")("ab", {97: None}))
print(repr("a\\nb\\x41\\u00e9\\'".encode("ascii", "backslashreplace").decode("unicode-escape")), "é".encode("ascii", "backslashreplace"), "a\nb\x01é".encode("unicode_escape"), b"a\xffb".decode("utf-8", "backslashreplace"))
"##);
    assert_eq!(
        out,
        "2 6 10 AB True [('x', 1), ('x', 2), ('y', 1), ('y', 2)]\n3 [3, 2, 1] {'a': 1, 'b': 1} (0, 1, 2)\nxyxyd a--b True False 1+2 False\nb\n\"a\\nbAé'\" b'\\\\xe9' b'a\\\\nb\\\\x01\\\\xe9' a\\xffb\n"
    );
}

#[test]
fn zlib_zipfile_frozensets_and_regex_flags() {
    let out = run(r##"
import zipfile, zlib, os, io
print(zlib.crc32(b"hello"), zlib.decompress(zlib.compress(b"abc" * 10)) == b"abc" * 10, zlib.adler32(b"x"))
path = "/t.zip"
with zipfile.ZipFile(path, "w", zipfile.ZIP_STORED) as z:
    info = zipfile.ZipInfo("pkg/a.py")
    info.external_attr = 0o755 << 16
    z.writestr(info, "x = 1\n")
    z.writestr("b.txt", b"bee", compress_type=zipfile.ZIP_DEFLATED)
with zipfile.ZipFile(path) as z:
    print(z.namelist(), z.read("pkg/a.py"), z.read("b.txt"), z.getinfo("b.txt").compress_type)
print(zipfile.is_zipfile(path))
import marshal, functools, re
f = marshal.loads(marshal.dumps(frozenset([1])))
print(type(f).__name__, type({1}).__name__, f == frozenset([1]))
try:
    f.add(2)
except AttributeError as e:
    print("frozen")
try:
    bytes.fromhex("0 1")
except ValueError:
    print("bad hex")
print(bytes.fromhex(" 0a 1b"))
calls = []
class K:
    def __init__(self, n): self.n = n
    def __eq__(self, o): return True
    def __hash__(self): return 1
@functools.lru_cache(maxsize=2)
def g(k):
    calls.append(k.n)
    return k.n
a, b = K(1), K(2)
g(a); g(b); g(K(3))
print(calls)
print(re.findall(r'\B', ' ', re.ASCII), re.findall(r'\B', ''), [m.start() for m in re.finditer(r'\B', ' x  ', re.A)], re.search("b", "abc", re.I).start(), re.match("A", "abc", re.I) is not None)
"##);
    assert_eq!(
        out,
        "907060870 True 7929977\n['pkg/a.py', 'b.txt'] b'x = 1\\n' b'bee' 8\nTrue\nfrozenset set True\nfrozen\nbad hex\nb'\\n\\x1b'\n[1, 2, 3]\n['', ''] [] [0, 3, 4] 1 True\n"
    );
}
