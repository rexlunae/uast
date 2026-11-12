//! Python's object model as programs use it: protocols, metaclasses,
//! classes deriving from built-in types, and the library built on them.

mod common;
use common::run;

#[test]
fn objects_define_indexing_calls_iteration_and_missing_members() {
    let out = run(r##"
class S:
    def __init__(self, n): self.n = n
    def __getitem__(self, k): return self.n + "[" + str(k) + "]"
    def __setitem__(self, k, v): print("set", k, v)
    def __delitem__(self, k): print("del", k)
    def __call__(self, *a, **k): return (a, sorted(k))
    def __getattr__(self, name): return "missing " + name
class M:
    def __class_getitem__(cls, k): return (cls.__name__, k)
s = S("s")
s[1] = 2
del s[3]
print(s[0], s(1, x=2), s.nothing, M["k"])
class Count:
    def __init__(self): self.n = 0
    def __iter__(self): return self
    def __next__(self):
        self.n += 1
        if self.n > 3:
            raise StopIteration
        return self.n
print(list(Count()), [x * 2 for x in Count()], callable(s), callable(Count()))
def f(): pass
f.tag = "t"
print(f.tag, f.__dict__)
"##);
    assert_eq!(
        out,
        "set 1 2\ndel 3\ns[0] ((1,), ['x']) missing nothing ('M', 'k')\n[1, 2, 3] [2, 4, 6] True False\nt {'tag': 't'}\n"
    );
}

#[test]
fn metaclasses_annotations_and_locals() {
    let out = run(r##"
class NodeType(type):
    def __new__(mcs, name, bases, d):
        storage = []
        storage.extend(getattr(bases[0] if bases else object, "fields", ()))
        storage.extend(d.get("fields", ()))
        d["fields"] = tuple(storage)
        d.setdefault("abstract", False)
        return type.__new__(mcs, name, bases, d)
    def describe(cls):
        return cls.__name__ + str(cls.fields)
class Node(metaclass=NodeType):
    fields = ("a",)
class Sub(Node):
    fields = ("b",)
    abstract = True
print(Node.fields, Sub.fields, Sub.abstract, Node.abstract)
print(type(Sub) is NodeType, isinstance(Sub, NodeType), Sub.describe())
class A:
    x: int
    y: str = "y"
print(A.__annotations__)
class K:
    def make(n):
        return lambda self: n
    for method in "one", "two":
        locals()[method] = make(method)
    del method, make
print(K().one(), K().two(), hasattr(K, "method"))
def g(a, b=2):
    c = 3
    seen = locals()
    d = 4
    return sorted(seen)
print(g(1))
"##);
    assert_eq!(
        out,
        "('a',) ('a', 'b') True False\nTrue True Sub('a', 'b')\n{'x': 'int', 'y': 'str'}\none two False\n['a', 'b', 'c']\n"
    );
}

#[test]
fn classes_derive_from_str_tuple_and_dict() {
    let out = run(r##"
class Markup(str):
    def __new__(cls, base=""):
        return super().__new__(cls, base)
    def __add__(self, other):
        return self.__class__(str.__add__(self, other.upper()))
    def __repr__(self):
        return "Markup(%s)" % str.__repr__(self)
m = Markup("<b>")
print(m, repr(m), isinstance(m, str), len(m), m.upper(), repr(m + "x"), "-".join([m, "y"]), m == "<b>", m[1:])
class Pair(tuple):
    def __new__(cls, *members):
        return super().__new__(cls, members)
p = Pair(1, 2)
a, b = p
print(p, p[0], len(p), list(p), isinstance(p, tuple), a + b)
class D(dict):
    pass
d = D(a=1)
d["b"] = 2
print(d["a"], len(d), sorted(d), d.get("b"), "a" in d, dict(d))
"##);
    assert_eq!(
        out,
        "<b> Markup('<b>') True 3 <B> Markup('<b>X') <b>-y True b>\n(1, 2) 1 2 [1, 2] True 3\n1 2 ['a', 'b'] 2 True {'a': 1, 'b': 2}\n"
    );
}

#[test]
fn enum_collections_abc_and_typing() {
    let out = run(r##"
import enum
from collections import abc, deque, ChainMap
import typing as t
class Mode(enum.Enum):
    NONE = "none"
    ALL = "all"
class Auto(enum.Enum):
    a = enum.auto()
    b = enum.auto()
print(Mode.NONE, repr(Mode.ALL), Mode("all") is Mode.ALL, Mode["NONE"].value, list(Mode), len(Mode), Auto.b.value)
@abc.Mapping.register
class R:
    pass
class It:
    def __iter__(self): return iter([])
print(isinstance({}, abc.Mapping), isinstance([], abc.Mapping), isinstance(R(), abc.Mapping), isinstance(It(), abc.Iterable), isinstance(5, abc.Iterable))
q = deque([1, 2], maxlen=3)
q.appendleft(0)
q.append(3)
c = ChainMap({"a": 1}, {"a": 0, "b": 2})
print(list(q), c["a"], c["b"], "b" in c, sorted(c))
T = t.TypeVar("T")
class P(t.NamedTuple):
    const: t.Optional[int]
    src: str = "s"
class G(t.Generic[T]):
    pass
print(P(1), P(1).src, t.cast(int, 3), t.Optional[int] is not None, G is G[int])
"##);
    assert_eq!(
        out,
        "Mode.NONE <Mode.ALL: 'all'> True none [<Mode.NONE: 'none'>, <Mode.ALL: 'all'>] 2 2\nTrue False True True False\n[1, 2, 3] 1 2 True ['a', 'b']\nP(const=1, src='s') s 3 True True\n"
    );
}

#[test]
fn regular_expressions_with_lookarounds_and_small_modules() {
    let out = run(r##"
import re
print(re.findall(r"(?<!\.)\bab", ".ab ab"), re.sub("([a-z])(?=[A-Z])", r"\1_", "fooBarBaz"))
print(re.match(r"(?x) a [#] b  # comment", "a#b").group(), bool(re.search(r"a$", "a\n")), re.search(r"a\Z", "a\n"))
print(re.search(r"(?P<q>['\"]).*?(?P=q)", "x 'y' z").group())
import io, operator, functools, random
s = io.StringIO()
s.write("one\ntwo\n")
s.seek(0)
print(s.readline(), s.read(), operator.itemgetter(1)([5, 6]), operator.attrgetter("real")(3))
print(random.Random(1).randrange(10) == random.Random(1).randrange(10))
from urllib.parse import quote, urlencode
print(quote("a b/ü"), urlencode({"x": "1 2"}))
"##);
    assert_eq!(
        out,
        "['ab'] foo_Bar_Baz\na#b True None\n'y'\none\n two\n 6 3\nTrue\na%20b/%C3%BC x=1+2\n"
    );
}

#[test]
fn pickle_properties_identity_and_small_modules() {
    let out = run(r##"
import pickle, uuid, functools, fnmatch
class Point:
    def __init__(self, x, y):
        self.x = x
        self.y = y
    @property
    def total(self):
        return self.x + self.y
    @total.setter
    def total(self, value):
        self.x = value - self.y
data = {"a": [1, 2.5, "s", b"b", None, True], "p": Point(1, 2), "t": (1, (2,))}
data["self"] = data["a"]
back = pickle.loads(pickle.dumps(data))
print(back["a"], back["p"].x, back["p"].total, back["t"], back["self"] is back["a"])
p = Point(1, 2)
p.total = 10
print(p.x, Point.__module__, Point.total.fget(p), id(p) == id(p), id(p) != id(Point(1, 2)))
print((258).to_bytes(2, "big"), int.from_bytes(b"\x01\x02", "little"))
u = uuid.UUID("12345678-1234-5678-1234-567812345678")
print(u, u.hex, u == uuid.UUID(u.hex))
@functools.lru_cache(maxsize=None)
def fib(n):
    return n if n < 2 else fib(n - 1) + fib(n - 2)
print(fib(30), functools.reduce(lambda a, b: a * b, [1, 2, 3, 4]), functools.partial(pow, 2)(5))
print(fnmatch.fnmatch("a.py", "*.py"), fnmatch.filter(["a.py", "b.txt"], "*.t?t"))
"##);
    assert_eq!(
        out,
        "[1, 2.5, 's', b'b', None, True] 1 3 (1, (2,)) True\n8 __main__ 10 True True\nb'\\x01\\x02' 513\n12345678-1234-5678-1234-567812345678 12345678123456781234567812345678 True\n832040 24 32\nTrue ['b.txt']\n"
    );
}

#[test]
fn descriptors_caches_marshal_and_equality() {
    let out = run(r##"
import functools, marshal
calls = []
class C:
    @functools.cached_property
    def x(self):
        calls.append(1)
        return 5
    @functools.lru_cache(maxsize=None)
    def twice(self, n):
        return n * 2
    @property
    def p(self):
        return self._p
    @p.setter
    def p(self, v):
        self._p = v
    @p.deleter
    def p(self):
        calls.append("deleted")
        del self._p
class Typed:
    def __init__(self):
        self.seen = []
    def __get__(self, instance, owner):
        return ("got", instance is None)
    def __set__(self, instance, value):
        instance.__dict__["_t"] = value
class H:
    t = Typed()
c = C()
print(c.x, c.x, len(calls), c.twice(4))
c.p = 3
del c.p
print(calls, hasattr(c, "_p"))
h = H()
h.t = 9
print(h.t, H.t, h._t)
@functools.lru_cache(maxsize=2)
def f(n):
    calls.append(n)
    return n
for n in (1, 2, 1, 3, 1):
    f(n)
print(calls[-3:])
print(id(None) != id(0), id(False) != id(0), id(True) != id(1))
data = {"a": (1, 2.5, None, True), "b": [b"x", "é"], "c": {3, 4}}
print(marshal.loads(marshal.dumps(data)) == data)
try:
    marshal.dumps(object())
except ValueError as e:
    print("refused", e)
print({1} == {1}, [{1}] == [{1}], {"k": frozenset([2])} == {"k": frozenset([2])})
print(bytes.fromhex("00 ff1a"))
"##);
    assert_eq!(
        out,
        "5 5 1 8\n[1, 'deleted'] False\n('got', False) ('got', True) 9\n[1, 2, 3]\nTrue True True\nTrue\nrefused unmarshallable object\nTrue True True\nb'\\x00\\xff\\x1a'\n"
    );
}

#[test]
fn multiple_inheritance_follows_c3_order() {
    let out = run(r##"
class C: pass
class D:
    def foo(self): return "D"
class A(C, D): pass
class B(C):
    def foo(self): return "B"
    def bar(self): return "B" + super().bar()
class E(D):
    def bar(self): return "E"
class X(A, B): pass
print(X().foo(), [c.__name__ for c in X.__mro__][:5])
class Y(B, E): pass
print(Y().bar())
try:
    class Z(C, B): pass
except TypeError:
    print("refused")
"##);
    assert_eq!(out, "B ['X', 'A', 'B', 'C', 'D']\nBE\nrefused\n");
}
