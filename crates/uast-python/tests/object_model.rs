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

/// What an object has is read without asking its `__getattr__`, which is
/// asked by whoever reads the member once that has failed: so
/// `object.__getattribute__` inside `__getattr__` ends, where it used to
/// call `__getattr__` again without end (an object standing for another,
/// made without `__init__` as unpickling makes it). `getattr` with a
/// default and `hasattr` take an AttributeError the program raises for a
/// missing member, and no other error. The expectations are CPython's.
#[test]
fn what_an_object_has_is_read_without_asking_its_missing_member_method() {
    let out = run(r##"
import pickle
def t(label, f):
    try:
        print(label, "->", repr(f()))
    except BaseException as e:
        print(label, "!!", type(e).__name__)
calls = []
class Asks(object):
    """Reads what it has itself from inside __getattr__."""
    def __getattr__(self, name):
        calls.append(name)
        return object.__getattribute__(self, '_target')
t("missing, read from __getattr__", lambda: Asks().x)
print("asked", calls)
class Both(object):
    def __getattribute__(self, name):
        calls.append("all:" + name)
        return object.__getattribute__(self, name)
    def __getattr__(self, name):
        calls.append("missing:" + name)
        raise AttributeError(name)
b = Both()
b.v = 1
del calls[:]
t("there", lambda: b.v)
t("missing", lambda: b.w)
t("missing, default", lambda: getattr(b, "w", "default"))
t("missing, hasattr", lambda: hasattr(b, "w"))
print("asked", calls)
class Bare(object):
    def __getattr__(self, name):
        raise AttributeError
class Mine(AttributeError):
    pass
class Own(object):
    def __getattr__(self, name):
        raise Mine(name)
class Other(object):
    def __getattr__(self, name):
        raise KeyError(name)
t("bare, default", lambda: getattr(Bare(), "x", "default"))
t("bare, hasattr", lambda: hasattr(Bare(), "x"))
t("bare, no default", lambda: getattr(Bare(), "x"))
t("own error, default", lambda: getattr(Own(), "x", "default"))
t("own error, hasattr", lambda: hasattr(Own(), "x"))
t("another error, default", lambda: getattr(Other(), "x", "default"))
t("another error, hasattr", lambda: hasattr(Other(), "x"))
class Props(object):
    @property
    def gone(self):
        raise AttributeError("gone")
    @property
    def broken(self):
        raise ValueError("broken")
t("property missing, default", lambda: getattr(Props(), "gone", "default"))
t("property missing, hasattr", lambda: hasattr(Props(), "gone"))
t("property broken, default", lambda: getattr(Props(), "broken", "default"))
t("property broken, hasattr", lambda: hasattr(Props(), "broken"))
class Backed(Props):
    def __getattr__(self, name):
        return "fallback " + name
t("property missing, with __getattr__", lambda: Backed().gone)
t("property broken, with __getattr__", lambda: Backed().broken)
t("no member, with __getattr__", lambda: Backed().other)
class Stand(object):
    """Stands for another object: reads its named members from it. Made
    without __init__ (as unpickling makes it) it has no target yet, and
    reads as any other object does."""
    def __init__(self, name, shown):
        self._name = name
        self._target = None
        self._shown = shown
    def __getattr__(self, name):
        try:
            target = object.__getattribute__(self, '_target')
            shown = object.__getattribute__(self, '_shown')
        except AttributeError:
            return object.__getattribute__(self, name)
        if target is not None and name in shown:
            return getattr(target, name)
        raise AttributeError
    def __getattribute__(self, name):
        try:
            target = object.__getattribute__(self, '_target')
        except AttributeError:
            return object.__getattribute__(self, name)
        if target is None:
            return object.__getattribute__(self, name)
        return object.__getattribute__(self, name)
class Thing(object):
    def __init__(self, label):
        self.label = label
        self.stands = []
s = Stand("first", ["label"])
t("unresolved, own", lambda: s._name)
t("unresolved, shown", lambda: s.label)
t("unresolved, default", lambda: getattr(s, "label", "default"))
thing = Thing("the thing")
s._target = thing
thing.stands.append(s)
t("resolved, shown", lambda: s.label)
t("resolved, not shown", lambda: s.stands)
t("resolved, hasattr", lambda: (hasattr(s, "label"), hasattr(s, "stands"), hasattr(s, "_name")))
empty = Stand.__new__(Stand)
t("made without init, own", lambda: empty._name)
t("made without init, default", lambda: getattr(empty, "__setstate__", None))
t("made without init, hasattr", lambda: hasattr(empty, "_target"))
def again(o):
    return pickle.loads(pickle.dumps(o))
t("pickled unresolved", lambda: (again(Stand("u", ["label"]))._name, again(Stand("u", ["label"]))._target))
def whole():
    other = again(thing)
    stand = other.stands[0]
    return other.label, stand._name, stand.label, stand._target is other, stand._shown
t("pickled with its target", whole)
written = b'\x80\x04\x95t\x00\x00\x00\x00\x00\x00\x00\x8c\x08__main__\x94\x8c\x05Thing\x94\x93\x94)\x81\x94}\x94(\x8c\x05label\x94\x8c\x05there\x94\x8c\x06stands\x94]\x94h\x00\x8c\x05Stand\x94\x93\x94)\x81\x94}\x94(\x8c\x05_name\x94\x8c\x01w\x94\x8c\x07_target\x94h\x03\x8c\x06_shown\x94]\x94h\x05aubaub.'
def read():
    other = pickle.loads(written)
    stand = other.stands[0]
    return other.label, stand._name, stand.label, stand._target is other
t("written by CPython", read)
"##);
    assert_eq!(
        out,
        r##"missing, read from __getattr__ !! AttributeError
asked ['x']
there -> 1
missing !! AttributeError
missing, default -> 'default'
missing, hasattr -> False
asked ['all:v', 'all:w', 'missing:w', 'all:w', 'missing:w', 'all:w', 'missing:w']
bare, default -> 'default'
bare, hasattr -> False
bare, no default !! AttributeError
own error, default -> 'default'
own error, hasattr -> False
another error, default !! KeyError
another error, hasattr !! KeyError
property missing, default -> 'default'
property missing, hasattr -> False
property broken, default !! ValueError
property broken, hasattr !! ValueError
property missing, with __getattr__ -> 'fallback gone'
property broken, with __getattr__ !! ValueError
no member, with __getattr__ -> 'fallback other'
unresolved, own -> 'first'
unresolved, shown !! AttributeError
unresolved, default -> 'default'
resolved, shown -> 'the thing'
resolved, not shown !! AttributeError
resolved, hasattr -> (True, False, True)
made without init, own !! AttributeError
made without init, default -> None
made without init, hasattr -> False
pickled unresolved -> ('u', None)
pickled with its target -> ('the thing', 'first', 'the thing', True, ['label'])
written by CPython -> ('there', 'w', 'there', True)
"##
    );
}
