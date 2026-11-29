"""Named tuples as CPython's are: copies, deep copies and pickles at every
protocol, what `__reduce_ex__` and `__reduce__` give, `tuple.__new__` of
a named tuple type, class patterns by place and by name, the type's own
members, and its fields as properties that refuse to be set. Then
`__get__`, `__set__` and `__delete__` of a property of the program's."""
import collections, copy, copyreg, pickle
from collections import namedtuple

def say(label, f):
    try:
        print(label, repr(f()))
    except Exception as e:
        print(label, type(e).__name__, e)

def say_type(f):
    try:
        return f()
    except TypeError as e:
        return str(e)

P = namedtuple("P", "x y")
Q = namedtuple("Q", ["a", "b", "c"], defaults=[3])
p = P(1, [2])

# Copies: a copy is the tuple itself, a deep copy copies its elements.
say("copy", lambda: (copy.copy(p), type(copy.copy(p)).__name__, copy.copy(p) is p))
say("deepcopy", lambda: (lambda d: (d, type(d).__name__, d.y is p.y, d.y == p.y))(copy.deepcopy(p)))
say("deepcopy shared", lambda: (lambda d: (d, d[0] is d[1], d[0] is p))(copy.deepcopy([p, p])))
say("Q copy", lambda: copy.copy(Q(1, 2)))
say("replace copy", lambda: copy.copy(p._replace(x=7)))

class R(namedtuple("R", "u v")):
    def total(self):
        return self.u + self.v

say("subclass copy", lambda: (lambda c: (c, type(c).__name__, c.total()))(copy.copy(R(1, 2))))
say("subclass deepcopy", lambda: (lambda c: (c, type(c).__name__))(copy.deepcopy(R([1], 2))))
say("subclass pickle", lambda: (lambda c: (c, type(c).__name__))(pickle.loads(pickle.dumps(R(1, 2)))))

# Pickles, made again by the type at every protocol.
for proto in range(pickle.HIGHEST_PROTOCOL + 1):
    say("pickle %d" % proto, lambda: (lambda r: (r, type(r).__name__, r == p, r.y is p.y))(pickle.loads(pickle.dumps(p, proto))))
    say("Q pickle %d" % proto, lambda: pickle.loads(pickle.dumps(Q(1, 2), proto)))
say("pickle shared", lambda: (lambda r: (r[0] is r[1], type(r[0]).__name__))(pickle.loads(pickle.dumps([p, p]))))
say("pickle in dict", lambda: pickle.loads(pickle.dumps({"k": Q(1, 2, 5)})))
say("pickle in itself", lambda: (lambda r: r.y[0] is r)(pickle.loads(pickle.dumps((lambda t: (t.y.append(t), t)[1])(P(1, []))))))

# What a copy or a pickle asks of the tuple.
def parts(r):
    return (r[0].__name__,) + tuple(v.__name__ if isinstance(v, type) else v for v in r[1]) + (r[2:],)
say("getnewargs", lambda: p.__getnewargs__())
for proto in range(6):
    say("reduce_ex %d" % proto, lambda: parts(p.__reduce_ex__(proto)))
say("reduce", lambda: parts(p.__reduce__()))
say("reduce through type", lambda: parts(P.__reduce_ex__(p, 0)))
say("reduce_ex bool", lambda: parts(p.__reduce_ex__(True)))
say("reduce_ex none", lambda: p.__reduce_ex__())
say("reduce_ex two", lambda: p.__reduce_ex__(1, 2))
say("reduce_ex text", lambda: p.__reduce_ex__("a"))
say("reduce_ex huge", lambda: p.__reduce_ex__(2 ** 70))
say("reduce_ex keyword", lambda: p.__reduce_ex__(protocol=1))
say("reduce one", lambda: p.__reduce__(1))
say("reduce of nothing", lambda: P.__reduce__())

# tuple.__new__ and copyreg's reconstructor, which protocols 0 and 1 call.
say("tuple new tuple", lambda: tuple.__new__(tuple, [1, 2]))
say("tuple new P", lambda: (lambda t: (t, type(t).__name__, t.x))(tuple.__new__(P, [1, 2])))
say("tuple new P range", lambda: tuple.__new__(P, range(2)))
say("tuple new int", lambda: tuple.__new__(int, [1]))
say("tuple new five", lambda: tuple.__new__(5, [1]))
say("tuple new nothing", lambda: tuple.__new__())
say("tuple new builtin", lambda: tuple.__new__(len, [1]))
class T(tuple):
    pass
say("tuple new T", lambda: (lambda t: (t, type(t).__name__))(tuple.__new__(T, [1, 2])))
say("reconstructor", lambda: (lambda t: (t, type(t).__name__))(copyreg._reconstructor(P, tuple, (1, 2))))
say("list new list", lambda: list.__new__(list, [1, 2]))
say("int new str", lambda: int.__new__(str, 1))

# What the type says of itself.
say("type", lambda: (repr(P), str(Q), repr((P, tuple))))
say("doc", lambda: (P.__doc__, Q.__doc__))
say("rename doc", lambda: namedtuple("N", "a def", rename=True).__doc__)
say("slots", lambda: P.__slots__)
say("match_args", lambda: (P.__match_args__, Q.__match_args__))
say("module", lambda: (P.__module__, namedtuple("M", "a", module="elsewhere").__module__, namedtuple("M", "a", module=None).__module__))
say("module repr", lambda: repr(namedtuple("M", "a", module="elsewhere")))
say("no dict", lambda: hasattr(p, "__dict__"))

# Fields: properties of the type that read a tuple's element by place.
say("field doc", lambda: (P.x.__doc__, P.y.__doc__))
say("field get", lambda: (P.x.__get__(p), P.y.__get__(p, P)))
say("field same", lambda: (P.x is P.x, P.x.__get__(None, P) is P.x))
say("field on tuple", lambda: P.x.__get__((7, 8)))
say("field on short tuple", lambda: P.y.__get__((7,)))
say("field set", lambda: setattr(p, "x", 5))
say("field set other", lambda: setattr(p, "z", 5))
def delete_field():
    del p.x
def delete_other():
    del p.z
say("field delete", delete_field)
say("field delete other", delete_other)
say("field set through", lambda: P.x.__set__(p, 5))
say("field delete through", lambda: P.x.__delete__(p))
say("after", lambda: p)
say("delete from int", lambda: delattr(5, "x"))

# What the program gives the type: a tuple reads it as an object reads
# its class's members, and copies and pickles ask it.
F = namedtuple("F", "x y")
F.total = lambda self: self.x + self.y
F.half = property(lambda self: self.x / 2)
F.ORIGIN = 0
say("method", lambda: F(1, 2).total())
say("property", lambda: F(1, 2).half)
say("class attribute", lambda: F(1, 2).ORIGIN)
say("of the type", lambda: (F(1, 2).__doc__, F(1, 2).__module__, F(1, 2)._field_defaults))
F._replace = lambda self, **changes: "replaced"
say("replace given", lambda: F(1, 2)._replace(x=3))
A = namedtuple("A", "x")
A.__getnewargs__ = lambda self: (42,)
say("getnewargs given copy", lambda: copy.copy(A(1)))
say("getnewargs given pickle 0", lambda: pickle.loads(pickle.dumps(A(1), 0)))
say("getnewargs given pickle 2", lambda: pickle.loads(pickle.dumps(A(1), 2)))
B = namedtuple("B", "x")
B.__getnewargs__ = lambda self: 5
say("getnewargs not a tuple", lambda: copy.copy(B(1)))
C = namedtuple("C", "x")
C.__reduce_ex__ = lambda self, protocol: (C, (protocol,))
say("reduce_ex given copy", lambda: copy.copy(C(1)))
say("reduce_ex given pickle", lambda: pickle.loads(pickle.dumps(C(1), 3)))
D = namedtuple("D", "x")
D.__reduce__ = lambda self: (D, (7,))
say("reduce given copy", lambda: copy.copy(D(1)))
say("reduce given reduce_ex", lambda: (lambda r: (r[0].__name__, r[1]))(D(1).__reduce_ex__(2)))
say("reduce given pickle 0", lambda: pickle.loads(pickle.dumps(D(1), 0)))
E = namedtuple("E", "x")
E.__getstate__ = lambda self: {"k": 1}
say("getstate given 2", lambda: E(1).__reduce_ex__(2)[2:])
say("getstate given 0", lambda: E(1).__reduce_ex__(0)[2:])
H = namedtuple("H", "x")
H.__getnewargs_ex__ = lambda self: ((), {"x": self.x + 1})
H.__getnewargs__ = lambda self: (0,)
say("getnewargs_ex given copy", lambda: copy.copy(H(7)))
for proto in (0, 4, 5):
    say("getnewargs_ex given pickle %d" % proto, lambda: pickle.loads(pickle.dumps(H(7), proto)))
say("getnewargs_ex given reduce", lambda: (lambda r: (r[0].__name__, r[1][0].__name__) + r[1][1:] + r[2:])(H(7).__reduce_ex__(2)))
I = namedtuple("I", "x")
I.__getnewargs_ex__ = lambda self: ((self.x * 2,), {})
say("getnewargs_ex no names", lambda: (lambda r: (r[0].__name__, r[1][1:]))(I(3).__reduce_ex__(4)))
say("getnewargs_ex no names copy", lambda: copy.copy(I(3)))
for label, made in [("not a tuple", 5), ("length", ((), {}, 1)), ("first", ([], {})), ("second", ((), []))]:
    J = namedtuple("J", "x")
    J.__getnewargs_ex__ = (lambda made: lambda self: made)(made)
    say("getnewargs_ex " + label, lambda: J(1).__reduce_ex__(2))

# What the program replaces on the type, and what a tuple only holds.
K = namedtuple("K", "x y")
K.x = property(lambda self: 10)
say("field replaced", lambda: (K(1, 2).x, K(1, 2).y, K(1, 2)[0]))
K._fields = ("a",)
say("fields replaced", lambda: (K(1, 2)._fields, K._fields))
del K.y
say("field deleted", lambda: K(1, 2).y)
say("field deleted by place", lambda: K(1, 2)[1])
def delete_missing():
    del K.zz
say("delete missing", delete_missing)
M = namedtuple("M", "payload")
stored = property(lambda self: 42)
say("property held", lambda: M(stored).payload is stored)
say("property held as dict", lambda: M(stored)._asdict()["payload"] is stored)
class Described:
    def __get__(self, obj, owner):
        return ("got", type(obj).__name__, owner.__name__)
N = namedtuple("N", "x")
N.d = Described()
say("descriptor", lambda: N(1).d)
N.cm = classmethod(lambda cls, n: (cls.__name__, n))
N.sm = staticmethod(lambda n: n * 2)
say("class method", lambda: (N(1).cm(5), N.cm(6)))
say("static method", lambda: N(1).sm(5))
N.__qualname__ = "Outer.N"
say("type's names", lambda: (hasattr(N(1), "__qualname__"), hasattr(N(1), "__name__")))
class Outer:
    pass
Outer.Q = namedtuple("Q", "x")
Outer.Q.__qualname__ = "Outer.Q"
say("dotted pickle", lambda: (lambda r: (r, type(r).__name__))(pickle.loads(pickle.dumps(Outer.Q(1), 4))))

# The state is asked after what the tuple is made of.
order = []
O = namedtuple("O", "x")
O.__getnewargs__ = lambda self: (order.append("args"), (self.x,))[1]
O.__getstate__ = lambda self: (order.append("state"), None)[1]
say("order 2", lambda: (copy.copy(O(1)), list(order)))
order.clear()
say("order 0", lambda: (O(1).__reduce_ex__(0), list(order))[1])
order.clear()
O2 = namedtuple("O2", "x")
O2.__getnewargs_ex__ = lambda self: (order.append("args_ex"), ((self.x,), {}))[1]
O2.__getstate__ = lambda self: (order.append("state"), None)[1]
say("order ex", lambda: (copy.copy(O2(1)), list(order)))
B2 = namedtuple("B2", "x")
B2.__getnewargs__ = lambda self: 5
B2.__getstate__ = lambda self: (order.append("never"), None)[1]
order.clear()
say("order refused", lambda: copy.copy(B2(1)))
say("order refused asked", lambda: list(order))

# Arguments by name before protocol 4, made again through functools.partial
# as CPython's pickler makes them.
def make_h(cls, x):
    return tuple.__new__(cls, (x,))
H3 = namedtuple("H3", "x")
H3.__new__ = make_h
H3.__getnewargs_ex__ = lambda self: ((), {"x": self.x + 1})
for proto in range(6):
    say("names pickle %d" % proto, lambda: pickle.loads(pickle.dumps(H3(7), proto)))
H4 = namedtuple("H4", "x")
H4.__getnewargs_ex__ = lambda self: ((), {"x": self.x + 1})
def refused_new(proto):
    try:
        pickle.dumps(H4(7), proto)
    except pickle.PicklingError as e:
        return str(e).split(">: ", 1)[1]
for proto in (2, 3):
    say("names default new %d" % proto, lambda: refused_new(proto))
say("new names", lambda: (H4.__new__.__module__, H4.__new__.__qualname__, H4.__new__.__name__, H4.__new__.__doc__))
say("docs", lambda: (H4.__doc__, namedtuple("E0", "").__doc__, namedtuple("E0", "").__new__.__doc__))
import functools
def f(a, b=0, **k):
    return (a, b, k)
part = functools.partial(f, 1, b=2)
say("partial reduce", lambda: (lambda r: (r[0] is functools.partial, r[1][0] is f, r[2][0] is f, r[2][1:]))(part.__reduce__()))
for proto in (0, 2):
    say("partial pickle %d" % proto, lambda: (pickle.dumps(part, proto), pickle.loads(pickle.dumps(part, proto))()))
say("partial copy", lambda: copy.copy(part)())
# Any name is the function's, `func` and `self` too.
def made_of(cls, func=0, self=0):
    return tuple.__new__(cls, (func, self))
T2 = namedtuple("T2", "func self")
T2.__new__ = made_of
T2.__getnewargs_ex__ = lambda self: ((), {"func": self.func + 1, "self": self.self + 1})
for proto in range(6):
    say("names func self %d" % proto, lambda: pickle.loads(pickle.dumps(T2(1, 2), proto)))
def given(*a, **k):
    return (a, k)
say("partial names", lambda: (functools.partial(given, func=1, self=2)(), functools.partial(given)(func=1, self=2)))
# What a partial holds is kept as it is, shared with what else holds it,
# and its attributes are its state's.
counted = functools.partial(dict, count=1)
def shared(proto):
    again, keywords = pickle.loads(pickle.dumps((counted, counted.keywords), proto))
    keywords["count"] = 2
    return again()
for proto in (0, 2, 4):
    say("partial shared %d" % proto, lambda: shared(proto))
say("partial copy shared", lambda: (copy.copy(counted).keywords is counted.keywords, copy.copy(counted).args is counted.args))
class Partial(functools.partial):
    def __init__(self, *a, **k):
        self.default = 1
held = Partial(len, "ab")
del held.default
say("partial deleted attribute", lambda: (hasattr(copy.copy(held), "default"), hasattr(pickle.loads(pickle.dumps(held, 2)), "default"), type(copy.copy(held)).__name__, held()))
held.extra = 5
say("partial kept attribute", lambda: (copy.copy(held).extra, pickle.loads(pickle.dumps(held, 2)).extra))
# A property of its class is not asked to set or delete what it restores.
class Cached(functools.partial):
    def __init__(self, *a, **k):
        self.__dict__["cache"] = 1
    @property
    def cache(self):
        return self.__dict__["cache"]
    @property
    def note(self):
        return self.__dict__.get("note")
    @note.setter
    def note(self, value):
        self.__dict__["note"] = ("set", value)
cached = Cached(len, "abc")
del cached.__dict__["cache"]
cached.note = 1
say("partial property copy", lambda: (lambda c: ("cache" in c.__dict__, c.note, c()))(copy.copy(cached)))
for proto in (0, 2, 4):
    say("partial property pickle %d" % proto, lambda: (lambda c: ("cache" in c.__dict__, c.note, c()))(pickle.loads(pickle.dumps(cached, proto))))
# Nor is a `__dict__` of its class's own asked where its state goes.
class Snapshot(functools.partial):
    @property
    def __dict__(self):
        return {}
snap = Snapshot(len, "abc")
snap.extra = 5
say("partial dict property", lambda: ((copy.copy(snap)(), copy.copy(snap).extra), [(lambda c: (c(), c.extra))(pickle.loads(pickle.dumps(snap, proto))) for proto in (0, 2, 4)]))

# What CPython's pickler refuses of a reduction, in its words, and
# `copyreg.__newobj__` and `__newobj_ex__` before protocol 2, where they
# are called as any other callable is.
class Reduced:
    def __init__(self, reduction):
        self.reduction = reduction
    def __reduce__(self):
        return self.reduction
    def __repr__(self):
        return "Reduced()"
class Elsewhere:
    pass
def remade(*a):
    return a
def reduced(reduction, protos=(0, 2, 4)):
    def attempt(proto):
        try:
            loaded = pickle.loads(pickle.dumps(Reduced(reduction(Reduced)), proto))
        except pickle.PicklingError as e:
            return str(e)
        return loaded if isinstance(loaded, tuple) else type(loaded).__name__
    return [attempt(proto) for proto in protos]
say("reduce kinds", lambda: (reduced(lambda c: 5), reduced(lambda c: [remade, ()]), reduced(lambda c: (remade,)), reduced(lambda c: (remade, ()) + (None,) * 5)))
say("reduce items", lambda: (reduced(lambda c: (5, ())), reduced(lambda c: (remade, [1])), reduced(lambda c: (remade, (), None, [1])), reduced(lambda c: (remade, (), None, None, [1])), reduced(lambda c: (remade, (), None, None, None, 5))))
say("reduce globals", lambda: (reduced(lambda c: "remade"), reduced(lambda c: "absent")))
say("newobj refused", lambda: (reduced(lambda c: (copyreg.__newobj__, ()), (2, 4)), reduced(lambda c: (copyreg.__newobj__, (5,)), (2, 4)), reduced(lambda c: (copyreg.__newobj__, (Elsewhere,)), (0, 1, 2))))
# The class an object says it has is read through `__class__`, as a proxy
# gives another's.
class Proxy:
    @property
    def __class__(self):
        return Elsewhere
    def __reduce__(self):
        return (copyreg.__newobj__, (Elsewhere,))
say("newobj proxy", lambda: [type(pickle.loads(pickle.dumps(Proxy(), proto))).__name__ for proto in (2, 4)])
# An iterator is one by its class, whatever its `__getattribute__` says,
# and is taken as it is, whatever its `__iter__` would give or if it has
# none.
class Steps:
    def __init__(self):
        self.done = False
    def __next__(self):
        if self.done:
            raise StopIteration
        self.done = True
        return 42
    def __getattribute__(self, name):
        if name == "__next__":
            raise AttributeError(name)
        return object.__getattribute__(self, name)
class Hidden(Steps):
    def __iter__(self):
        return iter([])
class Listed(list):
    def __init__(self, steps=Hidden):
        self.steps = steps
    def __reduce__(self):
        return (Listed, (), None, self.steps())
say("reduce hidden iterator", lambda: [pickle.loads(pickle.dumps(Listed(steps), proto)) for steps in (Hidden, Steps) for proto in (0, 2)])
say("newobj ex refused", lambda: (reduced(lambda c: (copyreg.__newobj_ex__, (c, ())), (2, 4)), reduced(lambda c: (copyreg.__newobj_ex__, (5, (), {})), (2, 4)), reduced(lambda c: (copyreg.__newobj_ex__, (c, 123, {})), (2, 3, 4, 5)), reduced(lambda c: (copyreg.__newobj_ex__, (c, (), None)), (2, 4))))
class Remade:
    def __reduce__(self):
        return (copyreg.__newobj_ex__, (Remade, (), {}))
for proto in range(6):
    say("newobj ex %d" % proto, lambda: (lambda d: (d, type(pickle.loads(d)).__name__))(pickle.dumps(Remade(), proto)))
# A builtin type's `__new__` is bound to the type, and pickled as
# `getattr(type, "__new__")`: what a class with no `__new__` of its own,
# or a named tuple type without its own, is made again by before
# protocol 4.
say("builtin new", lambda: (Elsewhere.__new__ is object.__new__, object.__new__.__self__, tuple.__new__.__self__))
for proto in (0, 2):
    say("builtin new pickle %d" % proto, lambda: [(pickle.dumps(new, proto), pickle.loads(pickle.dumps(new, proto)) is new) for new in (object.__new__, tuple.__new__)])
say("builtin new pickle 4", lambda: [pickle.loads(pickle.dumps(new, 4)) is new for new in (object.__new__, tuple.__new__)])
Bare = namedtuple("Bare", "a")
del Bare.__new__
Bare.__getnewargs_ex__ = lambda self: ((), {"a": 1})
for proto in (2, 3):
    say("deleted new names %d" % proto, lambda: pickle.dumps(Bare((5,)), proto))
    say("deleted new names loaded %d" % proto, lambda: pickle.loads(pickle.dumps(Bare((5,)), proto)))

# Tuples and dicts of classes deriving from them, taken for what they hold.
class Args(tuple):
    pass
class Names(dict):
    pass
class Iter(tuple):
    def __iter__(self):
        return iter((99,))
S1 = namedtuple("S1", "x")
S1.__getnewargs_ex__ = lambda self: (Args((self.x + 1,)), {})
say("args subclass", lambda: (copy.copy(S1(1)), S1(1).__reduce_ex__(2)[1][1:]))
S2 = namedtuple("S2", "x")
S2.__getnewargs_ex__ = lambda self: ((), Names(x=self.x + 1))
say("names subclass", lambda: (copy.copy(S2(1)), type(S2(1).__reduce_ex__(2)[1][2]).__name__, pickle.loads(pickle.dumps(S2(1), 4))))
S3 = namedtuple("S3", "x")
S3.__getnewargs_ex__ = lambda self: Args(((self.x + 1,), {}))
say("outer subclass", lambda: copy.copy(S3(1)))
S4 = namedtuple("S4", "x")
S4.__getnewargs__ = lambda self: Iter((self.x + 1,))
say("getnewargs subclass", lambda: (copy.copy(S4(1)), pickle.loads(pickle.dumps(S4(1), 2)), [type(a).__name__ for a in S4(1).__reduce_ex__(2)[1]]))
S5 = namedtuple("S5", "x")
S5.__getnewargs_ex__ = lambda self: (Iter((self.x + 1,)), {})
say("args own iter", lambda: (copy.copy(S5(1)), pickle.loads(pickle.dumps(S5(1), 4))))
# From protocol 4 on, the arguments are pickled as they were given, as
# their classes pickle them.
class Reduced(dict):
    def __reduce__(self):
        return (dict, ({"x": 42},))
S6 = namedtuple("S6", "x")
S6.__getnewargs_ex__ = lambda self: ((), Reduced(x=self.x + 1))
for proto in (4, 5):
    say("names reduced %d" % proto, lambda: pickle.loads(pickle.dumps(S6(1), proto)))
say("names reduced copy", lambda: copy.copy(S6(1)))
class ReducedArgs(tuple):
    def __reduce__(self):
        return (tuple, ((50,),))
S7 = namedtuple("S7", "x")
S7.__getnewargs_ex__ = lambda self: (ReducedArgs(()), {"x": self.x + 1})
say("args reduced", lambda: pickle.loads(pickle.dumps(S7(1), 4)))
say("names subclass bytes", lambda: pickle.dumps(S2(1), 4))

# What every type has, which none lets go of.
M = namedtuple("M", "x")
for name in ("__module__", "__doc__", "__name__", "__qualname__", "__bases__", "__dict__", "__mro__"):
    say("delete " + name, lambda: delattr(M, name))
say("delete then pickle", lambda: pickle.loads(pickle.dumps(M(1), 4)))
class Plain:
    pass
say("delete class module", lambda: delattr(Plain, "__module__"))

# A type whose `__new__` the program deleted or replaced, or that it gave
# an `__init__`: a call of it runs them as CPython's does.
D = namedtuple("D", "x")
del D.__new__
say("new deleted", lambda: (D([9]), D([9]).x, type(D([9])).__name__))
say("new deleted names", lambda: D(x=1))
say("new deleted more", lambda: D(1, 2))
say("new deleted copy", lambda: copy.copy(D([9])))
say("new deleted make", lambda: (D._make([4]), D([9])._replace(x=3)))
E = namedtuple("E", "x")
E.__new__ = lambda cls, *a, **k: tuple.__new__(cls, (42,))
say("new replaced", lambda: (E(1), E._make([1])))
inits = []
F = namedtuple("F", "x")
F.__init__ = lambda self, *a, **k: inits.append((a, k))
say("init", lambda: (F(3), F(x=4), inits))
F.__init__ = lambda self, *a: 5
say("init returns", lambda: F(3))
F.__init__ = lambda self, *a, **k: inits.append(k)
del F.__new__
say("init names without new", lambda: (F([3], flag=1), inits[-1]))
N3 = namedtuple("N3", "x")
N3.__new__ = classmethod(lambda owner, cls, x: tuple.__new__(cls, (x, owner.__name__)))
say("new class method", lambda: tuple(N3(3)))
N4 = namedtuple("N4", "x")
N4.__new__ = staticmethod(lambda cls, x: tuple.__new__(cls, (x * 2,)))
say("new static method", lambda: N4(3))
# What a replaced `__new__` makes of a class deriving from the type is
# initialized by its class; anything else is not.
Base = namedtuple("Base", "x")
class Child(Base):
    def __init__(self, *a):
        self.ready = a
Base.__new__ = lambda cls, x: tuple.__new__(Child, (x,))
say("new makes derived", lambda: (Base(1), Base(1).ready, type(Base(1)).__name__))
Other = namedtuple("Other", "x")
Other.__new__ = lambda cls, x: 7
Other.__init__ = lambda self, x: inits.append("never")
say("new makes other", lambda: (Other(1), inits[-1]))
# An `__init__` returns None, through a class deriving from the type too.
Returns = namedtuple("Returns", "x")
Returns.__init__ = lambda self, x: 5
class DerivedReturns(Returns):
    pass
say("derived init returns", lambda: DerivedReturns(3))
class PlainReturns:
    def __init__(self):
        return Plain()
say("plain init returns", lambda: PlainReturns())
class Gives:
    def __init__(self, given):
        return given
say("init returns kinds", lambda: [say_type(lambda: Gives(v)) for v in (int, P, copy, len, {}, object())])

# Classes deriving from a named tuple type read its members as they are
# now, whether it changed before they were made or after.
B = namedtuple("B", "x y")
class Sub(B):
    pass
del B.x
say("derived deleted", lambda: Sub(1, 2).x)
class Sub2(B):
    pass
say("derived later deleted", lambda: Sub2(1, 2).x)
B.z = 5
say("derived set", lambda: Sub(1, 2).z)
B.y = property(lambda self: "y!")
say("derived replaced", lambda: (Sub(1, 2).y, Sub(1, 2)[1]))
L1 = namedtuple("L1", "x y")
del L1.y
L1.w = 3
L1.x = property(lambda self: "x!")
class SubL(L1):
    pass
say("derived after changes", lambda: (SubL(1, 2).x, SubL(1, 2).w, hasattr(SubL(1, 2), "y"), SubL(1, 2)))
NewBase = namedtuple("NewBase", "x")
NewBase.__new__ = lambda cls, *a: tuple.__new__(cls, (len(a),))
class Sub3(NewBase):
    pass
say("derived new", lambda: Sub3(7, 8, 9))

# A class method's function is the one it was given.
def cm(cls, n):
    return (cls.__name__, n)
N2 = namedtuple("N2", "x")
N2.cm = classmethod(cm)
say("class method function", lambda: (N2(1).cm.__func__ is cm, N2.cm.__func__ is cm, N2(1).cm.__self__ is N2))
say("decorated function", lambda: (classmethod(cm).__func__ is cm, classmethod(cm).__wrapped__ is cm, staticmethod(cm).__func__ is cm))

# A pickle names the type, which must be what loading the pickle finds.
Point = namedtuple("Point", "x y")
old = Point(1, 2)
Point = namedtuple("Point", "y x")
for proto in (0, 2, 4):
    say("rebound %d" % proto, lambda: pickle.dumps(old, proto))
def local():
    L = namedtuple("L", "a")
    return pickle.dumps(L(1))
say("local", local)
say("type not found", lambda: pickle.dumps(namedtuple("Gone", "a")))
say("type itself", lambda: pickle.loads(pickle.dumps(Point)) is Point)

# Class patterns: by place through `__match_args__`, and by name.
def match(v):
    match v:
        case P(x, y):
            return "P", x, y
        case Q(a, b, c=c):
            return "Q", a, b, c
        case _:
            return "other"
say("match P", lambda: match(P(1, 2)))
say("match Q", lambda: match(Q(1, 2)))
say("match tuple", lambda: match((1, 2)))
def match_by_name(v):
    match v:
        case P(x=1, y=y):
            return "x is 1", y
        case P(x=x):
            return "x", x
say("match by name", lambda: (match_by_name(P(1, 9)), match_by_name(P(2, 9))))

# A property of the program's, through what a descriptor has.
class C:
    def __init__(self):
        self._v = 1
    @property
    def v(self):
        "the v"
        return self._v
    @v.setter
    def v(self, n):
        self._v = n
    w = property(lambda self: 2)
    also = w

def unnamed(self):
    return 3

c = C()
say("get", lambda: (C.v.__get__(c), C.v.__get__(c, C)))
say("get from none", lambda: C.v.__get__(None, C) is C.v)
say("get from none twice", lambda: C.v.__get__(None))
say("get none none", lambda: C.v.__get__(None, None))
say("get nothing", lambda: C.v.__get__())
say("get three", lambda: C.v.__get__(1, 2, 3))
say("set", lambda: (C.v.__set__(c, 5), c.v))
say("set one", lambda: C.v.__set__(c))
say("set no setter", lambda: C.w.__set__(c, 5))
say("delete no deleter", lambda: C.w.__delete__(c))
say("set second name", lambda: C.also.__set__(c, 5))
say("delete nothing", lambda: C.w.__delete__())
say("set by getter's name", lambda: property(unnamed).__set__(c, 1))
say("plain get", lambda: property().__get__(c))
say("plain set", lambda: property().__set__(c, 1))
say("plain delete", lambda: property().__delete__(c))
say("doc", lambda: C.v.__doc__)

# A copy with another getter takes that one's docstring when the
# property's was its getter's; one given stays.
class G:
    @property
    def v(self):
        "v's"
        return 1
    def w(self):
        "w's"
        return 2
    v2 = v.getter(w)
    v3 = v.setter(w)
    plain = property(doc="given")
    plain2 = plain.getter(w)
    bare = property(w).getter(None)
say("doc copies", lambda: (G.v.__doc__, G.v2.__doc__, G.v3.__doc__, G.plain2.__doc__, G.bare.__doc__))
