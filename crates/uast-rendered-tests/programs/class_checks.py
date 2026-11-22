"""isinstance and issubclass against object and type, which are the
interpreter's own classes and not whatever a program gives those names."""
import builtins, types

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
