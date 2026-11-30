"""`types.SimpleNamespace` as CPython's is: a type of its own, its repr,
equality, copies and pickles, and classes deriving from it. Then modules
that `types.ModuleType` makes and classes deriving from it, and what the
comparison with CPython found beside them: `len()` of an object with no
`__len__`, the refusals of `dict()` given pairs, `NotImplemented`, and
`copy.replace`."""
import collections, copy, importlib.machinery, importlib.util, pickle, sys, types

def say(label, f):
    try:
        print(label, repr(f()))
    except Exception as e:
        print(label, type(e).__name__, e)

SN = types.SimpleNamespace

class Named(types.SimpleNamespace):
    pass

class Needs(types.SimpleNamespace):
    def __init__(self, x):
        super().__init__(x=x, y=2)

class Shown(types.SimpleNamespace):
    def __repr__(self):
        return "Shown!"

# What it is.
ns = SN(a=1, b=[2])
say("type", lambda: (type(ns) is SN, type(ns).__name__, isinstance(ns, SN), isinstance(ns, dict)))
say("type names", lambda: (SN.__name__, SN.__qualname__, SN.__module__, repr(SN)))
say("repr", lambda: (repr(ns), str(ns)))
say("attributes", lambda: (ns.a, ns.b, hasattr(ns, "keys"), hasattr(ns, "items")))
ns.c = 3
del ns.a
say("set and deleted", lambda: (ns, vars(ns), ns.__dict__ is vars(ns)))
say("missing", lambda: ns.zz)
say("missing delete", lambda: delattr(ns, "zz"))
say("subscript", lambda: ns["b"])
say("length", lambda: len(ns))
say("iterate", lambda: list(ns))
say("hash", lambda: hash(ns))
say("dir", lambda: [k for k in dir(ns) if not k.startswith("__")])

# Made from a mapping or pairs, and keywords.
say("from dict", lambda: SN({"x": 1}, y=2))
say("from pairs", lambda: SN([("x", 1), ("y", 2)]))
say("from dict subclass", lambda: SN(collections.OrderedDict(z=1)))
say("keyword wins", lambda: SN({"x": 1}, x=2))
say("self keyword", lambda: SN(self=1, mapping_or_iterable=2))
d = {"a": 1}
s = SN(d)
d["b"] = 2
say("dict not shared", lambda: (s, s.__dict__ is d))
say("two given", lambda: SN(1, 2))
say("int given", lambda: SN(1))
say("number keys", lambda: SN({1: 2}))
say("short pair", lambda: SN([("x",)]))
say("not a pair", lambda: SN([1]))
say("subclass two given", lambda: Named(1, 2))

# Its repr: keys that are no names are left out, and one met again
# inside itself is `namespace(...)`.
odd = SN()
odd.__dict__[1] = 2
odd.__dict__[""] = 3
odd.k = "v"
say("odd keys", lambda: odd)
me = SN()
me.me = me
me.list = [me]
say("recursive", lambda: me)
say("nested", lambda: SN(inner=SN(x=1), other=Named(y=[SN()])))
say("subclass repr", lambda: (Named(q=1), Needs(5), Shown(a=1)))

# Equality: two namespaces compare as their attributes do, whatever
# their classes.
say("equal", lambda: (SN(a=1) == SN(a=1), SN(a=1) != SN(a=2), SN(a=1) == Named(a=1), Named(a=1) == SN(a=1)))
say("not equal to others", lambda: (SN(a=1) == {"a": 1}, SN() == 1, SN() != None))
say("eq method", lambda: (SN().__eq__(1), SN().__ne__(SN())))
say("ordered", lambda: SN(a=1) < SN(a=2))
say("ordered other", lambda: SN() < 1)

# Copies and pickles.
ns = SN(b=[2], c=3)
say("copy", lambda: (lambda c: (c, c is ns, c.b is ns.b, type(c) is SN))(copy.copy(ns)))
say("deepcopy", lambda: (lambda c: (c, c.b is ns.b, c.b == ns.b))(copy.deepcopy(ns)))
say("reduce", lambda: (lambda r: (r[0] is SN, r[1], r[2], r[2] is vars(ns)))(ns.__reduce__()))
for proto in range(6):
    say("pickle %d" % proto, lambda: (lambda back: (back, type(back) is SN, back == ns))(pickle.loads(pickle.dumps(ns, proto))))
say("bytes 0", lambda: pickle.dumps(SN(a=1), 0))
say("bytes 2", lambda: pickle.dumps(SN(a=1), 2))
say("bytes 4", lambda: pickle.dumps(SN(a=1), 4))
say("subclass pickle", lambda: (lambda back: (back, type(back) is Named))(pickle.loads(pickle.dumps(Named(q=[1]), 2))))
say("subclass deepcopy", lambda: (lambda c: (c, type(c) is Named))(copy.deepcopy(Named(q=[1]))))
say("needs copy", lambda: copy.copy(Needs(1)))
say("needs pickle", lambda: pickle.loads(pickle.dumps(Needs(1), 2)))
shared = SN()
say("shared", lambda: (lambda back: back[0] is back[1])(pickle.loads(pickle.dumps([shared, shared], 2))))
say("self holding", lambda: (lambda back: back.me is back)(pickle.loads(pickle.dumps(me, 2))))

# `__replace__` and `copy.replace`.
say("replace", lambda: (SN(a=1, b=2).__replace__(b=5), copy.replace(SN(a=1), c=3)))
say("replace keeps", lambda: (lambda o, r: (o, r, type(r) is Named))(*(lambda o: (o, copy.replace(o, a=0)))(Named(a=1))))
say("replace positional", lambda: SN().__replace__(1))
P = collections.namedtuple("P", "x y")

class DerivedP(P):
    pass

say("named tuple replace", lambda: (copy.replace(P(1, 2), y=5), P(1, 2).__replace__(x=0)))
say("derived named tuple replace", lambda: (lambda r: (r, type(r).__name__, DerivedP(1, 2).__replace__(x=3)))(copy.replace(DerivedP(1, 2), y=5)))
say("named tuple replace refused", lambda: copy.replace(P(1, 2), z=1))
say("replace unsupported", lambda: copy.replace(1))
say("replace nothing", lambda: copy.replace())
say("replace two", lambda: copy.replace(1, 2))
say("replace obj name", lambda: copy.replace(SN(obj=1), obj=2))

# Modules that `types.ModuleType` makes.
m = types.ModuleType("mod", "doc here")
say("module", lambda: (repr(m), m.__name__, m.__doc__, isinstance(m, types.ModuleType)))
say("module fields", lambda: list(vars(m).items()))
m.f = 1
say("module set", lambda: (m.f, vars(m)["f"], m.__dict__ is vars(m)))
del m.f
say("module deleted", lambda: hasattr(m, "f"))
say("module missing", lambda: m.nope)
say("module missing delete", lambda: delattr(m, "f"))
say("module kw", lambda: (lambda made: (repr(made), list(vars(made).items())))(types.ModuleType(name="n", doc=3)))
say("module no name", lambda: types.ModuleType())
say("module int name", lambda: types.ModuleType(1))
say("module three", lambda: types.ModuleType("a", "b", "c"))
say("module unknown", lambda: types.ModuleType("a", x=1))
say("module twice", lambda: types.ModuleType("a", name="b"))
m.port = 8080
say("module dict pickle", lambda: pickle.loads(pickle.dumps(vars(m)))["port"])
say("module dict deepcopy", lambda: copy.deepcopy(m.__dict__)["port"])
del m.port

class Name(str):
    pass

name = Name("named")
say("module str subclass name", lambda: (lambda made: (repr(made), made.__name__ is name))(types.ModuleType(name)))
spec = importlib.machinery.ModuleSpec("withorigin", None, origin="/x/y.py")
say("module from spec", lambda: (repr(importlib.util.module_from_spec(spec)), repr(importlib.util.module_from_spec(importlib.util.spec_from_loader("fromspec", loader=None)))))

class Shows:
    def __repr__(self):
        return "Shows()"

shown = types.ModuleType("shown")
shown.__loader__ = Shows()
say("module loader", lambda: repr(shown))
shown.__spec__ = importlib.machinery.ModuleSpec("shown", Shows())
say("module spec loader", lambda: repr(shown))
shown.__spec__ = {}
say("module empty spec", lambda: repr(shown))
shown.__spec__ = Shows()
say("module spec without name", lambda: repr(shown))

# A module met again inside its own repr ends as CPython's recursion does.
own = types.ModuleType("own")
own.__spec__ = importlib.machinery.ModuleSpec("own", own)
say("module own spec loader", lambda: repr(own))
say("module own spec loader in list", lambda: repr([own]))
filed = types.ModuleType("filed")
filed.__file__ = filed
say("module own file", lambda: repr(filed))
loads = types.ModuleType("loads")
loads.__loader__ = loads
say("module own loader", lambda: repr(loads))
say("module after recursion", lambda: repr(types.ModuleType("fine")))

class Module(types.ModuleType):
    def hello(self):
        return "hi " + self.__name__

mm = Module("sub")
say("module subclass", lambda: (repr(mm), mm.hello(), isinstance(mm, types.ModuleType), issubclass(Module, types.ModuleType)))
say("module subclass fields", lambda: list(vars(mm).items()))
selfish = Module("selfish")
selfish.__spec__ = importlib.machinery.ModuleSpec("selfish", selfish)
say("module subclass own spec loader", lambda: repr(selfish))
for proto in range(6):
    say("module subclass pickle %d" % proto, lambda: pickle.dumps(mm, proto))
say("module subclass copy", lambda: copy.copy(mm))
say("module subclass deepcopy", lambda: copy.deepcopy(mm))

class Hooked(types.ModuleType):
    def __copy__(self):
        return "copied"

    def __deepcopy__(self, memo):
        return "deep"

    def __reduce__(self):
        return (Hooked, ("again",))

say("module subclass hooks", lambda: (copy.copy(Hooked("h")), copy.deepcopy(Hooked("h")), repr(pickle.loads(pickle.dumps(Hooked("h"), 2)))))
say("module kinds", lambda: (isinstance(sys, types.ModuleType), isinstance(types, types.ModuleType), isinstance({"__name__": "x"}, types.ModuleType), isinstance(SN(__name__="x"), types.ModuleType)))
say("builtin modules", lambda: (int.__module__, dict.__module__, types.FunctionType.__module__, types.ModuleType.__module__, types.ModuleType.__name__, repr(types.ModuleType)))

# What the comparison found beside them.
class Iterable:
    def __iter__(self):
        return iter([1, 2])

class Sized(Iterable):
    def __len__(self):
        return 7

say("len iterable", lambda: len(Iterable()))
say("len sized", lambda: len(Sized()))
say("dict int pair", lambda: dict([1]))
say("dict long pair", lambda: dict([(1, 2, 3)]))
say("dict string pairs", lambda: dict(["ab", "c"]))
say("dict short pair", lambda: dict([[1]]))
say("update int pair", lambda: {}.update([(1, 2), 3]))
say("update long pair", lambda: {}.update([(1, 2), (3,)]))
say("not implemented", lambda: (NotImplemented, str(NotImplemented), [NotImplemented]))
say("not implemented type", lambda: (type(NotImplemented).__name__, type(NotImplemented) is types.NotImplementedType, isinstance(NotImplemented, types.NotImplementedType), NotImplemented.__class__ is types.NotImplementedType))
