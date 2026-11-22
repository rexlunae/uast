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
