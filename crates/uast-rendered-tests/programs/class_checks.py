"""isinstance and issubclass against object and type, which are the
interpreter's own classes and not whatever a program gives those names."""
import builtins, types
from collections import namedtuple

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
