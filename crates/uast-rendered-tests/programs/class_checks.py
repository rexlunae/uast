"""isinstance and issubclass against object and type, which are the
interpreter's own classes and not whatever a program gives those names."""
import builtins, types
from collections import namedtuple
from dataclasses import dataclass

def say(label, f):
    try:
        print(label, f())
    except BaseException as e:
        print(label, type(e).__name__, e)

class Plain: pass
class Meta(type):
    def __subclasscheck__(cls, other):
        return other is str
class Hooked(metaclass=Meta): pass
def gen():
    yield 1

# Everything is an object, and every class and type derives from object.
say("instances of object", lambda: [isinstance(v, object) for v in (1, "a", None, [], Plain(), Plain, Hooked, int, len, gen, gen(), types.GeneratorType)])
say("classes derive", lambda: [issubclass(t, object) for t in (Plain, Hooked, Meta, object, type, int, str, bool, list, dict, map, types.GeneratorType, types.FunctionType)])
say("classes are types", lambda: [isinstance(t, type) for t in (Plain, Hooked, Meta, object, type, int, types.GeneratorType, types.NoneType)])
say("values are not types", lambda: [isinstance(v, type) for v in (1, None, Plain(), len, gen, gen())])
say("metaclass", lambda: (isinstance(Hooked, Meta), isinstance(Plain, Meta), issubclass(Meta, type), type(Hooked) is Meta))
say("hook", lambda: (issubclass(str, Hooked), issubclass(int, Hooked)))
say("not a class", lambda: issubclass(1, object))
say("not a class second", lambda: issubclass(int, 1))
say("tuple of classes", lambda: (issubclass(int, (str, object)), isinstance(1, (str, object)), issubclass(int, (str, bytes))))

say("module types", lambda: [(isinstance(t, type), issubclass(t, object), type(t) is type) for t in (types.ModuleType, types.SimpleNamespace)])
say("module type shown", lambda: (repr(types.ModuleType), isinstance(types, types.ModuleType), isinstance({}, types.ModuleType)))

# A class deriving from one of Python's own types is a subclass of it.
class L(list): pass
class D(dict): pass
class S(str): pass
class I(int): pass
class T(tuple): pass
class E(Exception): pass
say("own types as bases", lambda: (issubclass(L, list), issubclass(D, dict), issubclass(S, str), issubclass(I, int), issubclass(T, tuple), issubclass(L, dict), issubclass(L, object), issubclass(E, Exception), issubclass(E, BaseException), issubclass(I, (str, int))))
say("their instances", lambda: (isinstance(L(), list), isinstance(I(3), int), isinstance(T(), tuple), isinstance(L(), dict), isinstance(S("a"), str)))
say("bool and int", lambda: (issubclass(bool, int), issubclass(int, bool), issubclass(bool, object), issubclass(bool, bool)))

# A named tuple type is a type of tuples, whatever the program calls it:
# one called `type` or `int` is not Python's own.
for name in ("P", "type", "int", "object", "list", "function"):
    Record = namedtuple(name, "field")
    class Child(Record): pass
    r = Record(1)
    say(name + " subclasses", lambda: (issubclass(Child, Record), issubclass(Meta, Record), issubclass(Plain, Record), issubclass(Record, Record), issubclass(Record, tuple), issubclass(Record, object), issubclass(Child, tuple), issubclass(int, Record), issubclass(type, Record)))
    say(name + " instances", lambda: (isinstance(r, Record), isinstance(Child(2), Record), isinstance(5, Record), isinstance(Plain, Record), isinstance(Plain(), Record), isinstance((1,), Record), isinstance(len, Record), isinstance([], Record), isinstance(r, tuple), isinstance(Record, type), isinstance(Child, type)))
    say(name + " type", lambda: (type(Record) is type, type(r) is Record, r.__class__ is Record, Record.__name__))

# Nor does it have what the built-in of its name has. A named tuple called
# `list` is hashed as a tuple is and has a tuple's methods, so a dataclass
# takes one as a default where it refuses a list.
OWN = {"list": list, "dict": dict, "set": set, "bytearray": bytearray, "str": str, "int": int}
for name in ("P", "list", "dict", "set", "bytearray", "str", "int"):
    Record = namedtuple(name, "field other")
    r = Record(1, "a")
    real = OWN.get(name)
    def default():
        @dataclass
        class Data:
            r: Record = Record(1, "a")
        return Data().r == r, Data().r is Data.r
    say(name + " as a default", default)
    say(name + " hashed", lambda: (Record.__hash__ is not None, r.__class__.__hash__ is not None, hash(r) == hash((1, "a")), type(r).__hash__ is tuple.__hash__, {r: 1}[r], len({Record: 1, real: 2})))
    say(name + " members", lambda: (hasattr(Record, "append"), hasattr(Record, "keys"), hasattr(Record, "add"), hasattr(Record, "upper"), hasattr(Record, "count"), hasattr(Record, "index"), hasattr(Record, "_make"), Record._fields))
    say(name + " through the type", lambda: (Record.count(r, 1), Record.index(r, "a"), Record.__len__(r), Record.__getitem__(r, 1), Record.__contains__(r, "a"), Record.__eq__(r, (1, "a")), Record.__add__(r, (3,)), list(Record.__iter__(r))))
    say(name + " not the built-in", lambda: real is not None and (Record is real, Record == real, isinstance(r, real), issubclass(Record, real), type(r) == real, isinstance(real(), Record)))
    # It is made by its own `__new__`, which a class deriving from it may
    # call by hand, and its values are started as a tuple's are.
    class Raised(Record):
        def __new__(cls, field):
            return Record.__new__(cls, field + 1, "made")
    class Started(Record):
        def __init__(self, *given):
            Record.__init__(self)
            self.started = True
    say(name + " made by hand", lambda: (Raised(1), type(Raised(1)) is Raised, Record.__new__(Record, 7, 8), Record.__new__(Record, other=1, field=2), type(Record.__new__(Record, 7, 8)) is Record, Record.__new__(tuple, 1, 2), Started(1, 2).started, Record.__init__(r), Record.__new__ is Record.__new__))
    say(name + " made of nothing", lambda: Record.__new__())
    say(name + " made of too much", lambda: Record.__new__(Record, 1, 2, 3))
    say(name + " made of too little", lambda: Record(1))
    say(name + " made of a name unknown", lambda: Record(1, 2, more=3))
    say(name + " made of a field twice", lambda: Record(1, 2, field=3))
    say(name + " made of another class", lambda: Record.__new__(Plain, 1, 2))
    say(name + " made of no class", lambda: Record.__new__(5, 1, 2))
    def annotated():
        def f(a: Record[int], b: "Record[int, str]" = None) -> Record[int]: return a
        class Holder:
            field: Record[int] = None
        return f(1), Holder.field
    say(name + " subscripted", lambda: (Record[int] is not None, annotated()))

# The type's `__new__` is `tuple.__new__(_cls, (fields...))`: it takes its
# fields as a call of the type does, and makes a tuple of whatever class
# of tuples it is given, by place or as `_cls`.
Pair = namedtuple("Pair", "x y", defaults=(5,))
Other = namedtuple("Other", "a b")
say("of another type", lambda: (Pair.__new__(Other, 1, 2), Pair.__new__(Other, y=2, x=1), type(Pair.__new__(Other, 1, 2)) is Other, Pair.__new__(Other, 1), Pair.__new__(Other, 1).b, Other.__new__(Pair, 1, 2), Pair.__new__(T, 1, 2), type(Pair.__new__(T, 1, 2)) is T))
say("class by name", lambda: (Pair.__new__(_cls=Pair, x=1), Pair.__new__(_cls=Other, x=1, y=2), Pair.__new__(_cls=tuple, y=1, x=2), Pair.__new__(y=1, x=2, _cls=Pair)))
say("class twice", lambda: Pair.__new__(Pair, _cls=Pair, x=1))
say("class twice, fields by place", lambda: Pair.__new__(1, 2, _cls=Pair))
say("no class, a name unknown", lambda: Pair.__new__(z=1))
say("no class, a field", lambda: Pair.__new__(x=1))
say("no class, both fields", lambda: Pair.__new__(x=1, y=2))
say("class by name, a field missing", lambda: Pair.__new__(_cls=Pair))
say("class by name, a name unknown", lambda: Pair.__new__(_cls=Pair, x=1, z=2))
say("class by name, not a class", lambda: Pair.__new__(_cls=5, x=1))
# A type nothing else holds can still be asked for its members.
say("of a type just made", lambda: (namedtuple("Gone", "x").__new__(tuple, 1), namedtuple("Gone", "x y")._make([1, 2]), namedtuple("Gone", "x")(3), namedtuple("Gone", "x")[int] is not None))
say("made of values", lambda: (Pair._make([1, 2]), Pair._make(iter("ab")), type(Pair._make([1, 2])) is Pair, Other._make(Pair(1, 2)), Pair._make(iterable=(3, 4))))
say("made of too few", lambda: Pair._make([1]))
say("made of too many", lambda: Pair._make([1, 2, 3]))
say("made of nothing", lambda: Pair._make())
say("made of no values", lambda: Pair._make(5))
# Fields may be called what the type's own methods call their arguments.
Classed = namedtuple("Classed", "cls")
class ByHand(Classed):
    def __new__(cls, value):
        return Classed.__new__(cls, cls=value)
class BySuper(Classed):
    def __new__(cls, value):
        return super().__new__(cls, cls=value)
class Bare(Classed): pass
say("a field called cls", lambda: (Classed(1), Classed(cls=2), Classed.__new__(Classed, cls=3), ByHand(4), BySuper(5), Bare(cls=6), Bare(7), Classed(1).cls, ByHand(4).cls, Classed(1)._replace(cls=9), Bare(7)._replace(cls=8)))
Selfed = namedtuple("Selfed", "self other")
class OfSelfed(Selfed): pass
say("a field called self", lambda: (Selfed(1, 2), Selfed(self=1, other=2), Selfed(1, 2)._replace(self=3), OfSelfed(1, 2)._replace(self=4), Selfed(1, 2).self))

# A tuple that another type's `__new__` made of a type may have fewer or
# more values than the type has fields. What reads it goes as far as both
# go, `_replace` makes it anew through `_make`, which refuses a count that
# is not the fields', and it cannot be shown. The methods are functions
# written in Python, and take and refuse their arguments as those do.
One = namedtuple("One", "x")
Two = namedtuple("Two", "x y")
Three = namedtuple("Three", "x y z", defaults=(7,))
class OfTwo(Two): pass
for label, made in (("type", Two), ("class", OfTwo)):
    short = One.__new__(made, 1)
    long = Three.__new__(made, 1, 2, 3)
    whole = made(1, 2)
    say(label + ", too few", lambda: (len(short), tuple(short), short.x, short._fields, short == (1,), short._asdict(), type(short) is made))
    say(label + ", too few, replaced", lambda: short._replace(y=2))
    say(label + ", too few, replaced by nothing", lambda: short._replace())
    say(label + ", too few, a name unknown", lambda: short._replace(q=2))
    say(label + ", too few, shown", lambda: repr(short))
    say(label + ", too few, as text", lambda: "%s" % (short,))
    say(label + ", too many", lambda: (len(long), tuple(long), long.x, long.y, long._asdict(), long._replace(y=5), long._replace()))
    say(label + ", too many, shown", lambda: str(long))
    say(label + ", replaced", lambda: (whole._replace(y=3), whole._replace(), made._replace(whole, x=0), type(whole._replace(y=3)) is made))
    say(label + ", replaced by place", lambda: whole._replace(3))
    say(label + ", replaced by two places", lambda: whole._replace(3, 4))
    say(label + ", replaced, a name unknown", lambda: whole._replace(q=3))
    say(label + ", replaced, two names unknown", lambda: whole._replace(q=3, y=0, r=4))
    say(label + ", replaced, no tuple", lambda: made._replace())
    say(label + ", replaced, the tuple by name", lambda: made._replace(self=whole))
    say(label + ", replaced, a plain tuple", lambda: made._replace((1, 2), y=3))
    say(label + ", made of one more", lambda: made._make([1, 2], 3))
    say(label + ", made of a name unknown", lambda: made._make([1, 2], more=3))
    say(label + ", made of both", lambda: made._make([1, 2], 3, more=4))
    say(label + ", made of values twice", lambda: made._make([1, 2], iterable=[3, 4]))
    say(label + ", made of only a name unknown", lambda: made._make(more=4))
    say(label + ", made by name", lambda: (made._make(iterable=[1, 2]), whole._make([3, 4]), whole._field_defaults, whole._fields))
    def unread():
        values = iter([1, 2])
        try:
            made._make(values, 3)
        except TypeError:
            pass
        return list(values)
    say(label + ", refused before it is read", unread)
    say(label + ", as a dict", lambda: (whole._asdict(), made._asdict(whole), made._asdict(self=whole)))
    say(label + ", as a dict of nothing", lambda: made._asdict())
    say(label + ", as a dict of more", lambda: whole._asdict(3))
    say(label + ", as a dict by a name", lambda: whole._asdict(a=3))
    say(label + ", made of too much and a name unknown", lambda: made.__new__(made, 1, 2, 3, z=4))
say("another's tuple", lambda: (Two._replace(OfTwo(1, 2), y=3), OfTwo._replace(Two(1, 2), y=3)))
# A default may hold the type it is a default of.
holder = []
Held = namedtuple("Held", "a b", defaults=(holder,))
holder.append(Held)
say("a default holding its type", lambda: (Held(1).b is holder, Held(1).b[0] is Held, Held.__new__(Held, 1).b is holder, Held._field_defaults["b"] is holder))

def refused():
    @dataclass
    class Data:
        r: list = []
say("a list as a default", refused)

# A class of the program's that is named `object` is its own class.
real = object
class object: pass
class Sub(object): pass
say("int, shadowed", lambda: (issubclass(int, object), issubclass(int, real), issubclass(int, builtins.object)))
say("class, shadowed", lambda: (issubclass(Plain, object), issubclass(Plain, real)))
say("derived, shadowed", lambda: (issubclass(Sub, object), issubclass(Sub, real)))
say("both ways", lambda: (issubclass(object, real), issubclass(real, object)))
say("kind, shadowed", lambda: (issubclass(type(gen()), object), issubclass(type(gen()), real)))
say("instances, shadowed", lambda: (isinstance(1, object), isinstance(Plain(), object), isinstance(Sub(), object), isinstance(object(), object), isinstance(int, object), isinstance(None, object)))
say("instances, real", lambda: (isinstance(1, real), isinstance(Plain(), real), isinstance(object(), real), isinstance(int, real), isinstance(len, real)))
say("tuple, shadowed", lambda: (issubclass(int, (object, str)), issubclass(int, (object, real))))
say("hooked, shadowed", lambda: (isinstance(Hooked, object), isinstance(Hooked, real), issubclass(Hooked, real)))

# And so is one named `type`.
kept = type
class type: pass
say("type, shadowed", lambda: (isinstance(Plain, type), isinstance(int, type), isinstance(Plain, kept), isinstance(int, kept), isinstance(type(), type)))
