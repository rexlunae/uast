"""What errors say: CPython's words for an element that is not there, a
name with no value, a member a value has not, operands an operator means
nothing for, a call whose arguments do not fit, what cannot be called,
gone through, indexed or hashed, division by zero and a module that is
not found; what a NameError, an AttributeError and an ImportError hold
by name; and the qualified names of functions."""
import os


def attempt(label, action):
    try:
        action()
        print(label, "| no error")
    except Exception as error:
        print(label, "|", type(error).__name__ + ":", error)


class Thing:
    def __init__(self):
        self.field = 1

    def method(self):
        def inner():
            return 0

        return inner

    def strict(self, a, b=2, *, k, m=4):
        return a

    lam = lambda self: 0

    class Nested:
        def deep(self):
            return 2

    @property
    def read_only(self):
        return 3

    write_only = property(None, lambda self, value: None)


class Empty:
    pass


class Text(str):
    pass


class Items(list):
    pass


def outer():
    def inner():
        return 0

    return inner


def plain(a, b=1):
    return a


def named(a, *, k):
    return a


def named_two(a, *, k, m):
    return a


def rest(a, *more, k=0, **others):
    return a


def none():
    return 0


# Elements that are not there.
def set_past():
    x = [1]
    x[3] = 0


def remove_past():
    x = [1]
    del x[3]


attempt("list", lambda: [1, 2][5])
attempt("list negative", lambda: [1, 2][-3])
attempt("empty list", lambda: [][0])
attempt("tuple", lambda: (1, 2)[5])
attempt("string", lambda: "ab"[5])
attempt("bytes", lambda: b"ab"[5])
attempt("list subclass", lambda: Items([1])[5])
attempt("string subclass", lambda: Text("a")[5])
attempt("set past", set_past)
attempt("remove past", remove_past)


# What is no position.
def set_named():
    x = [1]
    x["a"] = 1


def remove_named():
    x = [1]
    del x["a"]


attempt("list by string", lambda: [1]["a"])
attempt("tuple by string", lambda: (1,)["a"])
attempt("string by string", lambda: "s"["a"])
attempt("bytes by string", lambda: b"s"["a"])
attempt("list by float", lambda: [1][1.0])
attempt("list by none", lambda: [1][None])
attempt("list subclass by string", lambda: Items([1])["a"])
attempt("set by string", set_named)
attempt("remove by string", remove_named)


# Names with no value.
def local_before():
    print(early)
    early = 1


def free_missing():
    def inner():
        return captured

    value = inner()
    captured = 1
    return value


def remove_missing():
    del never_bound


def count_missing():
    global never_counted
    never_counted += 1


attempt("name", lambda: missing_name)
attempt("call of a name", lambda: missing_function())
attempt("removed name", remove_missing)
attempt("local", local_before)
attempt("free", free_missing)
attempt("counted", count_missing)
for label, action in [("name", lambda: missing_name), ("free", free_missing), ("local", local_before)]:
    try:
        action()
    except NameError as error:
        print(label, "holds", repr(error.name))
print(repr(NameError().name), repr(NameError("m").name), repr(NameError("m", name="n").name))

# Members a value has not.
thing = Thing()
attempt("object", lambda: Thing().nope)
attempt("class", lambda: Thing.nope)
attempt("nested class", lambda: Thing.Nested.nope)
attempt("module", lambda: os.nope)
attempt("submodule", lambda: os.path.nope)
attempt("string", lambda: "s".nope)
attempt("list", lambda: [].nope)
attempt("int", lambda: (1).nope)
attempt("none", lambda: None.nope)
attempt("dict", lambda: {}.nope)
attempt("tuple", lambda: (1, 2).nope)
attempt("set", lambda: set().nope)
attempt("frozenset", lambda: frozenset().nope)
attempt("bytes", lambda: b"".nope)
attempt("built-in function", lambda: len.nope)
attempt("method", lambda: Thing().method.nope)
attempt("lambda", lambda: (lambda: 0).nope)
attempt("function", lambda: outer.nope)
attempt("bool", lambda: True.nope)
attempt("float", lambda: 1.5.nope)
attempt("type", lambda: type.nope)
attempt("int type", lambda: int.nope)
attempt("str type", lambda: str.nope)
attempt("plain object", lambda: object().nope)
attempt("member of a member", lambda: Thing().field.nope)
attempt("call of a member", lambda: Thing().nope())
attempt("string subclass", lambda: Text("a").nope)
attempt("exception", lambda: ValueError("m").nope)
try:
    thing.nope
except AttributeError as error:
    print("object holds", repr(error.name), error.obj is thing, error.args)
try:
    Thing.nope
except AttributeError as error:
    print("class holds", repr(error.name), error.obj is Thing)
try:
    os.nope
except AttributeError as error:
    print("module holds", repr(error.name), error.obj is os)
try:
    "s".nope
except AttributeError as error:
    print("string holds", repr(error.name), repr(error.obj))
print(repr(AttributeError().name), repr(AttributeError("m").obj))
made = AttributeError("m", name="n", obj=5)
print(made.args, repr(made.name), repr(made.obj), made)


# Members that cannot be set or read.
def set_on(value):
    value.x = 1


def set_read_only():
    Thing().read_only = 2


attempt("set on string", lambda: set_on("s"))
attempt("set on list", lambda: set_on([]))
attempt("set on none", lambda: set_on(None))
attempt("set on int", lambda: set_on(1))
attempt("set on tuple", lambda: set_on((1,)))
attempt("no setter", set_read_only)
attempt("no getter", lambda: Thing().write_only)

# Operands an operator means nothing for.
attempt("int + str", lambda: 1 + "s")
attempt("str + int", lambda: "s" + 1)
attempt("str + none", lambda: "s" + None)
attempt("list + tuple", lambda: [1] + (2,))
attempt("tuple + list", lambda: (1,) + [2])
attempt("bytes + int", lambda: b"s" + 1)
attempt("bytes + str", lambda: b"s" + "s")
attempt("none + int", lambda: None + 1)
attempt("int + none", lambda: 1 + None)
attempt("str - str", lambda: "a" - "b")
attempt("dict + dict", lambda: {} + {})
attempt("list - list", lambda: [1] - [1])
attempt("list * str", lambda: [1] * "s")
attempt("str * float", lambda: "s" * 1.5)
attempt("float * str", lambda: 1.5 * "s")
attempt("str * str", lambda: "a" * "b")
attempt("tuple * none", lambda: (1,) * None)
attempt("none * none", lambda: None * None)
attempt("int / str", lambda: 1 / "s")
attempt("int // none", lambda: 1 // None)
attempt("none % int", lambda: None % 1)
attempt("int ** str", lambda: 2 ** "s")
attempt("int & str", lambda: 1 & "s")
attempt("int | none", lambda: 1 | None)
attempt("float ^ int", lambda: 1.5 ^ 1)
attempt("int << float", lambda: 1 << 1.5)
attempt("float & float", lambda: 1.5 & 1.5)
attempt("bool | float", lambda: True | 1.5)
attempt("float >> int", lambda: 1.5 >> 2)
attempt("int << str", lambda: 1 << "s")
attempt("str >> int", lambda: "s" >> 1)
attempt("object + object", lambda: Thing() + Thing())
attempt("object + int", lambda: Thing() + 1)
attempt("int - object", lambda: 1 - Thing())
attempt("str + object", lambda: "s" + Thing())
attempt("int < str", lambda: 1 < "s")
attempt("str <= int", lambda: "s" <= 1)
attempt("list > str", lambda: [1] > "s")
attempt("none >= none", lambda: None >= None)
attempt("none < none", lambda: None < None)
attempt("object < object", lambda: Thing() < Thing())
attempt("dict < dict", lambda: {} < {})
attempt("sorted", lambda: sorted([1, "s"]))
attempt("max", lambda: max(1, "s"))
attempt("sum", lambda: sum(["a"]))
attempt("- str", lambda: -"s")
attempt("- none", lambda: -None)
attempt("- list", lambda: -[1])
attempt("~ float", lambda: ~1.5)
attempt("~ str", lambda: ~"s")
attempt("- object", lambda: -Thing())
attempt("str in int", lambda: "s" in 5)
attempt("int in int", lambda: 5 in 5)
attempt("int not in none", lambda: 5 not in None)
attempt("object in object", lambda: Thing() in Thing())
attempt("int in str", lambda: 1 in "ab")
attempt("none in str", lambda: None in "ab")
attempt("str in bytes", lambda: "a" in b"ab")
attempt("none in bytes", lambda: None in b"ab")

# Division by zero.
attempt("int / 0", lambda: 1 / 0)
attempt("int // 0", lambda: 1 // 0)
attempt("int % 0", lambda: 1 % 0)
attempt("bool % 0", lambda: True % 0)
attempt("float / 0", lambda: 1.0 / 0)
attempt("int / 0.0", lambda: 1 / 0.0)
attempt("float // 0", lambda: 1.0 // 0)
attempt("int // 0.0", lambda: 2 // 0.0)
attempt("float % 0", lambda: 1.0 % 0)
attempt("0 ** -1", lambda: 0 ** -1)
attempt("0.0 ** -1", lambda: 0.0 ** -1)
attempt("0 ** -1.5", lambda: 0 ** -1.5)

# Calls whose arguments do not fit.
attempt("none given", lambda: (lambda a: a)())
attempt("too many", lambda: (lambda a: a)(1, 2))
attempt("unknown name", lambda: (lambda a: a)(b=1))
attempt("one of two", lambda: (lambda a, b: a)(1))
attempt("one of three", lambda: (lambda a, b, c: a)(1))
attempt("none of three", lambda: (lambda a, b, c: a)())
attempt("none of four", lambda: (lambda a, b, c, d: a)())
attempt("by name only", lambda: (lambda *, k: k)())
attempt("twice", lambda: (lambda a: a)(1, a=2))
attempt("plain none", lambda: plain())
attempt("plain three", lambda: plain(1, 2, 3))
attempt("plain unknown", lambda: plain(1, c=3))
attempt("plain twice", lambda: plain(1, 2, b=3))
attempt("plain unknown first", lambda: plain(1, c=3, a=2))
attempt("plain twice first", lambda: plain(1, a=2, c=3))
attempt("named", lambda: named(1))
attempt("named two", lambda: named_two(1))
attempt("named none", lambda: named_two())
attempt("named too many", lambda: named(1, 2))
attempt("named too many beside", lambda: named(1, 2, k=3))
attempt("named two too many beside", lambda: named_two(1, 2, 3, k=3, m=4))
attempt("rest none", lambda: rest())
attempt("rest by name", lambda: rest(more=1))
attempt("none takes one", lambda: none(1))
attempt("none takes two", lambda: none(1, 2))
attempt("none by name", lambda: none(k=1))
attempt("inner", lambda: outer()(1))
attempt("method", lambda: Thing().method(1))
attempt("method by name", lambda: Thing().method(k=1))
attempt("method's inner", lambda: Thing().method()(1))
attempt("nested method", lambda: Thing.Nested().deep(1))
attempt("class lambda", lambda: Thing().lam(1))
attempt("unbound method", lambda: Thing.method())
attempt("strict", lambda: Thing().strict())
attempt("strict by name", lambda: Thing().strict(1))
attempt("strict too many", lambda: Thing().strict(1, 2, 3, k=1))
attempt("constructor", lambda: Thing(1))
attempt("constructor by name", lambda: Thing(k=1))
attempt("no constructor", lambda: Empty(1))
attempt("no constructor by name", lambda: Empty(k=1))
attempt("nested no constructor", lambda: Thing.Nested(1, 2))

# What cannot be called, gone through, indexed or hashed.
def loop_over(value):
    for each in value:
        pass


def set_element(value):
    value[0] = 1


def remove_element(value):
    del value[0]


def spread(value):
    return [*value]


attempt("call int", lambda: (1)())
attempt("call none", lambda: None())
attempt("call string", lambda: "s"())
attempt("call object", lambda: Thing()())
attempt("call list", lambda: [1]())
attempt("call module", lambda: os())
attempt("loop over int", lambda: loop_over(5))
attempt("loop over none", lambda: loop_over(None))
attempt("loop over object", lambda: loop_over(Thing()))
attempt("loop over function", lambda: loop_over(outer))
attempt("iter of int", lambda: iter(5))
attempt("iter of object", lambda: iter(Thing()))
attempt("list of int", lambda: list(5))
attempt("tuple of none", lambda: tuple(None))
attempt("set of float", lambda: set(1.5))
attempt("dict of int", lambda: dict(5))
attempt("sorted of int", lambda: sorted(5))
attempt("sum of int", lambda: sum(5))
attempt("max of int", lambda: max(1))
attempt("zip of int", lambda: list(zip(5)))
attempt("enumerate of int", lambda: list(enumerate(5)))
attempt("extend by int", lambda: [1].extend(5))
attempt("next of int", lambda: next(5))
attempt("next of object", lambda: next(Thing()))
attempt("next of list", lambda: next([1]))
attempt("index int", lambda: (5)[0])
attempt("index none", lambda: None[0])
attempt("index object", lambda: Thing()[0])
attempt("index class", lambda: Thing[0])
attempt("index function", lambda: outer[0])
attempt("slice int", lambda: (5)[0:1])
attempt("slice object", lambda: Thing()[0:1])
attempt("set element of int", lambda: set_element(5))
attempt("set element of none", lambda: set_element(None))
attempt("set element of string", lambda: set_element("s"))
attempt("set element of tuple", lambda: set_element((1,)))
attempt("set element of object", lambda: set_element(Thing()))
attempt("remove element of tuple", lambda: remove_element((1,)))
attempt("remove element of string", lambda: remove_element("s"))
attempt("remove element of int", lambda: remove_element(5))
attempt("remove element of object", lambda: remove_element(Thing()))
attempt("remove element of none", lambda: remove_element(None))
attempt("remove element of float", lambda: remove_element(1.5))
attempt("remove element of bytes", lambda: remove_element(b"ab"))
attempt("remove element of set", lambda: remove_element({1}))
attempt("remove element of frozenset", lambda: remove_element(frozenset([1])))
attempt("remove element of keys", lambda: remove_element({}.keys()))
attempt("remove element of class", lambda: remove_element(Thing))
attempt("remove element of function", lambda: remove_element(len))
attempt("list key", lambda: {[1]: 2})
attempt("set in a set", lambda: {{1}})
attempt("dict key", lambda: {{}: 1})
attempt("read by list", lambda: {}[[1]])
attempt("read by dict", lambda: {}[{}])
attempt("set by list", lambda: {}.setdefault([1], 2))
attempt("set of lists", lambda: set([[1]]))
attempt("frozenset of dicts", lambda: frozenset([{}]))
attempt("hash list", lambda: hash([]))
attempt("hash dict", lambda: hash({}))
attempt("hash set", lambda: hash(set()))
attempt("list in dict", lambda: [] in {})
attempt("list in set", lambda: [] in {1})
attempt("dict in set", lambda: {} in {1})
attempt("add list", lambda: set().add([1]))
attempt("dict of pairs", lambda: dict([([1], 2)]))
attempt("fromkeys", lambda: dict.fromkeys([[1]]))
attempt("tuple with a list", lambda: {(1, [2]): 3})
attempt("tuple in a tuple with a dict", lambda: {(1, (2, {3: 4})): 1})
attempt("hash tuple with a set", lambda: hash((1, {2})))
attempt("set of a tuple with a list", lambda: {(1, [2])})
attempt("tuple with a list in set", lambda: (1, [2]) in {1})
attempt("tuple with a list in dict", lambda: (1, [2]) in {1: 2})
attempt("list not in set", lambda: [1] not in {1})
attempt("list in keys", lambda: [1] in {1: 2}.keys())
attempt("list in frozenset", lambda: [1] in frozenset())
attempt("get by list", lambda: {}.get([1]))
attempt("get by tuple with a list", lambda: {1: 2}.get((1, [2]), 3))
attempt("pop by list", lambda: {1: 2}.pop([1], None))
attempt("pop by tuple with a list", lambda: {1: 2}.pop((1, [2])))
# Nothing is looked for in a dict that holds nothing.
attempt("pop by list of nothing", lambda: {}.pop([1]))
attempt("pop by list of nothing or", lambda: print({}.pop([1], "or")))
attempt("discard list", lambda: set().discard([1]))
attempt("remove list", lambda: set().remove([1]))
# A set is looked for as the frozen set it equals.
attempt("set in set", lambda: print({1} in {frozenset([1])}, {2} in {frozenset([1])}))
attempt("set not in set", lambda: print({1} not in {frozenset([1])}))
attempt("set in frozenset", lambda: print({1} in frozenset([frozenset([1])])))
attempt("set in keys", lambda: {1} in {1: 2}.keys())
attempt("keys in set", lambda: {1: 2}.keys() in {frozenset([1])})
attempt("remove set", lambda: set().remove({1}))
attempt("discard set", lambda: print(set().discard({1})))
held = {frozenset([1]), 2}
held.remove({1})
print(held)
held = {frozenset([1]), 2}
held.discard({1})
held.discard(9)
print(held)
attempt("remove absent", lambda: {1}.remove(3))
attempt("remove absent tuple", lambda: {1}.remove((3, 4)))

# Modules that are not found.
def import_missing():
    import no_such_module_here


def import_from_missing():
    from no_such_package_here import name


def import_missing_part():
    import no_such_package_here.part


attempt("import", import_missing)
attempt("import from", import_from_missing)
attempt("import a part", import_missing_part)
try:
    import_missing()
except ImportError as error:
    print(type(error).__name__, repr(error.name), repr(error.path), repr(error.msg), error.args)

# What an ImportError, a NameError and an AttributeError take by name.
class OwnImport(ImportError):
    pass


class OwnValue(ValueError):
    pass


class Quiet(ImportError):
    def __init__(self, *args):
        pass


def show(label, make):
    try:
        error = make()
    except Exception as refused:
        print(label, "| refused:", type(refused).__name__ + ":", refused)
        return
    held = [repr(getattr(error, name, "-")) for name in ("msg", "name", "path", "name_from", "obj")]
    print(label, "|", type(error).__name__, error.args, " ".join(held), "|", error)


show("import all", lambda: ImportError("m", name="n", path="p", name_from="f"))
show("import one", lambda: ImportError("m"))
show("import none", lambda: ImportError())
show("import two", lambda: ImportError("a", "b"))
show("import two named", lambda: ImportError("a", "b", name="n"))
show("import unknown", lambda: ImportError("m", nope=1))
show("import msg", lambda: ImportError(msg="x"))
show("module not found", lambda: ModuleNotFoundError("m", name="n"))
show("own import", lambda: OwnImport("m", name="n"))
show("own import unknown", lambda: OwnImport("m", k=1))
show("quiet import", lambda: Quiet("m"))
show("name", lambda: NameError("m", name="n"))
show("name only", lambda: NameError(name="n"))
show("name unknown", lambda: NameError("m", k=1))
show("unbound", lambda: UnboundLocalError("m", name="n"))
show("attribute", lambda: AttributeError("m", name="n", obj=5))
show("attribute obj", lambda: AttributeError(obj=1))
show("attribute unknown", lambda: AttributeError("m", k=1, name="n"))
show("value", lambda: ValueError("m", name="n"))
show("own value", lambda: OwnValue("m", k=1))
show("key", lambda: KeyError("k", name="n"))
show("os", lambda: OSError(2, "m", k=1))
show("stop", lambda: StopIteration(1, k=2))
show("exit", lambda: SystemExit(1, k=2))
show("exception", lambda: Exception(k=1))
show("base", lambda: BaseException(k=1))
changed = ImportError("m", name="n")
changed.msg = "changed"
print(changed, changed.args)
changed.msg = 5
print(changed, changed.args)
print(KeyError("k"), KeyError("a", "b"), KeyError())


class KeyError(Exception):
    pass


# A class that is only called KeyError shows its argument as any other.
print(KeyError("k"))

# The qualified names of functions.
print(Thing.method.__qualname__, Thing.method.__name__)
print(Thing().method().__qualname__, Thing().method().__name__)
print(Thing.Nested.deep.__qualname__, Thing.Nested.deep.__name__)
print(Thing.lam.__qualname__, Thing.lam.__name__)
print((lambda: 0).__qualname__, (lambda: 0).__name__)
print(outer.__qualname__, outer().__qualname__, outer().__name__)
print(plain.__qualname__, plain.__name__, plain.__code__.co_name)
print(Thing.method.__code__.co_name, Thing.lam.__code__.co_name)


# What is made in a generator expression is named within it, and what is
# made in another comprehension where the comprehension stands.
def in_list():
    return [lambda: None for _ in (1,)][0]


def in_generator():
    return list((lambda: None) for _ in (1,))[0]


def in_dict():
    return {k: (lambda: k) for k in (1,)}[1]


def in_two():
    return list(list((lambda: None) for _ in (1,)) for _ in (1,))[0][0]


class Holder:
    made = [lambda: 0 for _ in (1,)]
    lazy = list((lambda: 0) for _ in (1,))

    def method(self):
        return list((lambda: 0) for _ in (1,))[0]

    def each(self):
        yield 1

    def lazily(self):
        def within():
            yield 2

        return within()


def made():
    yield 1


print(in_list().__qualname__, in_generator().__qualname__)
print(in_dict().__qualname__, in_two().__qualname__)
print([lambda: 0 for _ in (1,)][0].__qualname__)
print(list((lambda: 0) for _ in (1,))[0].__qualname__)
print((lambda: (lambda: 0))().__qualname__)
print(Holder.made[0].__qualname__, Holder.lazy[0].__qualname__)
print(Holder().method().__qualname__)
attempt("lambda in a generator", lambda: in_generator()(1, 2, 3))
attempt("lambda in a list", lambda: in_list()(1))
for generator in (made(), Holder().each(), Holder().lazily(), (x for x in ())):
    print(generator.__name__, generator.__qualname__)
print(in_generator.__qualname__, (x for x in ()).__qualname__)


# A dict that holds nothing asks no key for its hash when popping.
class Hashed:
    def __hash__(self):
        print("hashed")
        return 1


print({}.pop(Hashed(), "or"))
try:
    {}.pop(Hashed())
except LookupError as error:
    print(type(error).__name__)
print({1: 2}.pop(Hashed(), "or"))
print({}.get(Hashed(), "or"))
print(Hashed() in {})
print(Hashed() in set())


# Made again, an exception holds only what it is given then.
def held(label, error):
    names = ("msg", "name", "path", "name_from", "obj", "value", "code")
    fields = [repr(getattr(error, name, "-")) for name in names]
    print(label, "|", str(error), "|", error.args, "|", " ".join(fields))


again = ImportError("old")
held("made", again)
again.__init__("a", "b")
held("two", again)
again.__init__("one")
held("one", again)
again.__init__()
held("none", again)
again = ImportError("m", name="n", path="p", name_from="f")
held("named", again)
again.__init__("again")
held("again", again)
again.__init__("x", name="y")
held("renamed", again)
attempt("refused", lambda: again.__init__("z", k=1))
held("as it was", again)

again = NameError("m", name="n")
held("name", again)
again.__init__("again")
held("name again", again)
again.__init__(name="z")
held("name by name", again)

again = AttributeError("m", name="n", obj=5)
held("attribute", again)
again.__init__("again")
held("attribute again", again)
again.__init__("again", obj=7)
held("attribute obj", again)


class Mine(ImportError):
    def __init__(self, text):
        super().__init__(text, name="mine")


again = Mine("t")
held("mine", again)
again.__init__("u")
held("mine again", again)
ImportError.__init__(again)
held("mine bare", again)

again = StopIteration(1)
again.__init__(2, 3)
held("stop", again)
again.__init__()
held("stop bare", again)
again = SystemExit(3)
again.__init__()
held("exit bare", again)
again.__init__(4, 5)
held("exit two", again)


# Each built-in exception class has an initializer of its own, which is
# the one it is whatever object it is called on: BaseException's sets the
# arguments and nothing else the object holds.
def fields_of(label, error):
    names = ("msg", "name", "path", "name_from", "obj", "value", "code", "errno", "strerror", "filename")
    fields = [repr(getattr(error, name, "-")) for name in names]
    print(label, "|", type(error).__name__, "|", str(error), "|", error.args, "|", " ".join(fields))


e = ImportError("old", name="kept")
BaseException.__init__(e, "new")
fields_of("base on import", e)
Exception.__init__(e, "newer", "two")
fields_of("exception on import", e)
attempt("base keyword", lambda: BaseException.__init__(e, k=1))
attempt("base name keyword", lambda: BaseException.__init__(e, name="n"))
fields_of("after refused", e)

m = ModuleNotFoundError("gone", name="mod", path="p")
ImportError.__init__(m, "again")
fields_of("import on module", m)
m = ModuleNotFoundError("gone", name="mod", path="p")
Exception.__init__(m)
fields_of("exception on module", m)

n = NameError("m", name="n")
BaseException.__init__(n, "new")
fields_of("base on name", n)
u = UnboundLocalError("m", name="n")
NameError.__init__(u, "again")
fields_of("name on unbound", u)

a = AttributeError("m", name="n", obj=5)
Exception.__init__(a, "new")
fields_of("exception on attribute", a)

s = StopIteration(1)
BaseException.__init__(s, 5, 6)
fields_of("base on stop", s)
StopIteration.__init__(s, 7)
fields_of("stop on stop", s)
attempt("stop keyword", lambda: StopIteration.__init__(s, k=1))

x = SystemExit(3)
BaseException.__init__(x, 4)
fields_of("base on exit", x)
SystemExit.__init__(x, 5)
fields_of("exit on exit", x)

try:
    {}["k"]
except LookupError as found:
    k = type(found)("k")
BaseException.__init__(k, "a", "b")
fields_of("base on key", k)
LookupError.__init__(k, "c")
fields_of("lookup on key", k)

o = OSError(2, "x")
fields_of("os", o)
o.__init__(3, "y")
fields_of("os again", o)
BaseException.__init__(o, 4, "z")
fields_of("base on os", o)
OSError.__init__(o, 5, "w", "f")
fields_of("os on os", o)
f = FileNotFoundError(2, "x", "file")
Exception.__init__(f, "plain")
fields_of("exception on file", f)


class Own(OSError):
    def __init__(self, *args):
        super().__init__(*args)


w = Own(2, "x")
fields_of("own os", w)
w.__init__(3, "y", "g")
fields_of("own os again", w)
BaseException.__init__(w, 9)
fields_of("base on own os", w)


class Sub(ImportError):
    pass


b = Sub("s", name="n")
BaseException.__init__(b, "t")
fields_of("base on sub", b)
attempt("sub base keyword", lambda: BaseException.__init__(b, k=1))
attempt("sub keyword", lambda: b.__init__(k=1))
attempt("exception takes", lambda: Exception.__init__(5))
attempt("exception needs", lambda: Exception.__init__())
attempt("import needs", lambda: ImportError.__init__())
attempt("sub needs", lambda: type(b).__init__())
attempt("import takes", lambda: ImportError.__init__(ValueError("v"), name="n"))
print(ImportError.__init__ is BaseException.__init__, KeyError.__init__ is BaseException.__init__)
print(ModuleNotFoundError.__init__ is ImportError.__init__, ValueError.__init__ is Exception.__init__)
