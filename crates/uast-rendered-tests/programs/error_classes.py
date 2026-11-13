"""Errors of the class CPython raises: deleting a name that has no value,
the classes of OSError, powers of zero and powers to a modulus, what
cannot be hashed, what a class test and `str` take, a `with` of what is
no context manager, and the error classes of `re`, `struct` and `io`."""
import array
import io
import re
import struct


def attempt(label, action):
    try:
        print(label, action())
    except Exception as error:
        print(label, type(error).__name__)


# A name is deleted from the scope it is bound in, once.
x = 1
del x
try:
    del x
except NameError as error:
    print("module twice", type(error).__name__)
try:
    del never_bound
except NameError as error:
    print("module missing", type(error).__name__)
try:
    del len
except NameError as error:
    print("builtin", type(error).__name__)
print(len("ab"))


def local_twice():
    y = 1
    del y
    del y


def local_never():
    del z
    z = 1


def local_then_read():
    w = 1
    del w
    return w


g = 5


def global_declared():
    global g
    del g


def global_missing():
    global never_there
    del never_there


def shadows_global():
    del g2


g2 = 7


def closure():
    c = 1

    def inner():
        nonlocal c
        del c

    inner()
    return c


def closure_twice():
    c = 1

    def inner():
        nonlocal c
        del c

    inner()
    inner()


def rebind():
    v = 1
    del v
    v = 2
    return v


attempt("local twice", local_twice)
attempt("local never", local_never)
attempt("local then read", local_then_read)
attempt("global declared", global_declared)
attempt("global declared twice", global_declared)
attempt("global missing", global_missing)
attempt("shadows global", shadows_global)
attempt("closure", closure)
attempt("closure twice", closure_twice)
attempt("rebind", rebind)
print(g2)


class Body:
    a = 1
    del a
    try:
        del a
    except NameError as error:
        print("class twice", type(error).__name__)
    try:
        del g2
    except NameError as error:
        print("class outer", type(error).__name__)
    print(g2)


print(hasattr(Body, "a"), hasattr(Body, "g2"), g2)


class Direct:
    try:
        print(g2)
        g2 = 8
        del g2
        print(g2)
        del g2
    except NameError as error:
        print("direct", type(error).__name__)


def nested():
    class Inner:
        try:
            del g2
        except NameError as error:
            print("inner", type(error).__name__)

    return Inner


nested()
for i in range(2):
    pass
del i
try:
    print(i)
except NameError as error:
    print("loop variable", type(error).__name__)
try:
    raise ValueError("v")
except ValueError as e:
    del e
print("handler ok")
import os

del os
try:
    os
except NameError:
    print("module name gone")
exec("q = 1\ndel q\ntry:\n    del q\nexcept NameError:\n    print('exec twice')")

# Zero has no negative power.
zero = 0
attempt("0 ** -1", lambda: zero ** -1)
attempt("0.0 ** -1", lambda: 0.0 ** -1)
attempt("0 ** -1.5", lambda: zero ** -1.5)
attempt("pow(0, -2)", lambda: pow(zero, -2))
print(zero ** 0, 0.0 ** 0, 2 ** -1, zero ** 2, 0.0 ** 0.5, (-8) ** -1, 2.0 ** -2)
# It has the power of negative infinity, which is infinity.
infinity = float("inf")
for base, power in ((0.0, -infinity), (-0.0, -infinity), (zero, -infinity), (0.0, infinity), (0.0, -1e308), (-0.0, -3), (2.0, -infinity)):
    attempt("%r ** %r" % (base, power), lambda: base ** power)
    attempt("pow(%r, %r)" % (base, power), lambda: pow(base, power))

# A power to a modulus is a whole number's: a negative one is a power of
# the inverse, where the base has one.
for arguments in (
    (3, -1, 7), (zero, -1, 5), (2, -3, 9), (2, 10 ** 18, 7), (-2, 3, 5), (2, 3, -5), (2, 3, zero),
    (2, zero, 1), (2.0, 3, 5), (2, 3.0, 5), (2, 3, 5.0), (4, -1, 6), (3, -2, -7), (True, 3, 5),
    (2, 3, None), ("a", 2, 5), (10 ** 20, 3, 10 ** 9 + 7), (3, 10 ** 30, 10 ** 20 + 39),
    (-7, -5, 2 ** 126 + 1),
):
    attempt("pow%r" % (arguments,), lambda: pow(*arguments))
print(pow(2, 3, mod=5), pow(base=2, exp=3))
for call in (lambda: pow(zero, -1, 5), lambda: pow(2, 3, zero), lambda: pow(2.0, 3, 5), lambda: pow("a", 2, 5)):
    try:
        call()
    except (TypeError, ValueError) as error:
        print(error)

# What cannot be hashed is no element and no key.
attempt("a set in a set", lambda: {{1}})
attempt("a list in a set", lambda: {[1]})
attempt("a set as a key", lambda: {1: 2, {3}: 4})
attempt("a frozenset in a set", lambda: {frozenset({1})})
attempt("add a list", lambda: set().add([1]))
attempt("add a dict", lambda: set().add({1: 2}))
attempt("a list in a tuple in a set", lambda: {(1, [2])})
attempt("a set in a frozenset", lambda: frozenset([{1}]))
attempt("a set as a key, later", lambda: {}.setdefault({1}, 2))

# What a class test takes.
attempt("isinstance(1, 5)", lambda: isinstance(1, 5))
attempt("isinstance(1, (int, 5))", lambda: isinstance(1, (int, 5)))
attempt("isinstance(1, (str, 5))", lambda: isinstance(1, (str, 5)))
attempt("issubclass(1, int)", lambda: issubclass(1, int))
attempt("issubclass(int, 5)", lambda: issubclass(int, 5))
attempt("issubclass(int, 's')", lambda: issubclass(int, "s"))
print(isinstance(1, (str, (float, int))), issubclass(bool, (str, int)), isinstance("s", ()))
for call in (lambda: isinstance(1, 5), lambda: issubclass(1, int), lambda: issubclass(int, 5)):
    try:
        call()
    except TypeError as error:
        print(error)


# A class whose class answers the test is asked first, of anything.
class Answering(type):
    def __subclasscheck__(cls, other):
        print("asked of a subclass", getattr(other, "__name__", other))
        return True

    def __instancecheck__(cls, other):
        print("asked of an instance", other)
        return True


class Anything(metaclass=Answering):
    pass


class Nothing:
    pass


attempt("issubclass(42, Anything)", lambda: issubclass(42, Anything))
attempt("issubclass('s', (Anything,))", lambda: issubclass("s", (Anything,)))
attempt("issubclass(42, (int, Anything))", lambda: issubclass(42, (int, Anything)))
attempt("issubclass(42, (Anything, int))", lambda: issubclass(42, (Anything, int)))
attempt("issubclass(42, Nothing)", lambda: issubclass(42, Nothing))
attempt("issubclass(42, (Nothing, Anything))", lambda: issubclass(42, (Nothing, Anything)))
attempt("issubclass(42, ())", lambda: issubclass(42, ()))
attempt("issubclass(Nothing, (Anything, 5))", lambda: issubclass(Nothing, (Anything, 5)))
attempt("issubclass(Nothing, (5, Anything))", lambda: issubclass(Nothing, (5, Anything)))
attempt("isinstance(42, Anything)", lambda: isinstance(42, Anything))
attempt("isinstance(42, (Anything, 5))", lambda: isinstance(42, (Anything, 5)))
attempt("isinstance(42, (5, Anything))", lambda: isinstance(42, (5, Anything)))
attempt("isinstance(42, (int, 5))", lambda: isinstance(42, (int, 5)))
for call in (lambda: issubclass(42, (int, Anything)), lambda: issubclass(Nothing, (5, Anything)), lambda: isinstance(42, (5, Anything))):
    try:
        call()
    except TypeError as error:
        print(error)

# `str` of bytes and an encoding decodes them.
print(str(b"abc", "utf-8"), str(b"caf\xc3\xa9", encoding="utf-8"), str(b"caf\xe9", "latin-1"), str(bytearray(b"xy"), "ascii"))
print(str(b"a\xffb", "utf-8", "replace"), str(b"a\xffb", errors="ignore"), str(b"abc", errors="strict"), repr(str(b"", "utf-8")))
print(str(b"abc"), repr(str()), str(object=5), str("s"))
attempt("no such codec", lambda: str(b"a", "no-such-codec"))
attempt("decode, no such codec", lambda: b"a".decode("no-such-codec"))
attempt("encode, no such codec", lambda: "a".encode("no-such-codec"))
attempt("str(5, 'utf-8')", lambda: str(5, "utf-8"))
attempt("str('a', 'utf-8')", lambda: str("a", "utf-8"))
attempt("str([1], errors='strict')", lambda: str([1], errors="strict"))
attempt("not utf-8", lambda: str(b"\xff", "utf-8"))
attempt("not ascii", lambda: str(b"\xff", "ascii", "strict"))
for call in (lambda: str(5, "utf-8"), lambda: str("a", "utf-8"), lambda: str([1], errors="strict")):
    try:
        call()
    except TypeError as error:
        print(error)


# Bytes are decoded from what holds them, not from what can make them.
class Says:
    def __bytes__(self):
        return b"abc"


class Held(bytearray):
    pass


print(bytes(Says()), str(Held(b"cd"), "ascii"), str(array.array("b", [97, 98]), "ascii"))
try:
    str(Says(), "utf-8")
except TypeError as error:
    print(error)


# A buffer is read, not asked which bytes it is.
class Other(bytearray):
    def __bytes__(self):
        return b"xx\n"


class Raising(bytearray):
    def __bytes__(self):
        raise ValueError("no bytes")


class OtherArray(array.array):
    def __bytes__(self):
        return b"other"

    def tobytes(self):
        return b"other too"


print(str(Other(b"abc"), "utf-8"), str(Raising(b"abc"), "ascii"), str(OtherArray("B", [104, 105]), "ascii"))
print(bytes(Other(b"abc")), bytes(OtherArray("B", [104, 105])))


# An OSError is of the class its error number names, when it is raised as
# OSError itself with a number and a message.
def raised(*arguments):
    try:
        raise OSError(*arguments)
    except OSError as error:
        return type(error).__name__


for number in (1, 2, 3, 4, 10, 11, 13, 17, 20, 21, 32, 104, 110, 111, 99999):
    print(number, raised(number, "msg"), raised(number, "msg", "file"))
print(raised("only text"), raised(2), raised(), raised(2, "m", "f", 9, "g"), raised(1, 2, 3, 4, 5, 6))
print(IOError is OSError, EnvironmentError is OSError, type(IOError(2, "msg")).__name__)
print(type(FileNotFoundError(13, "msg")).__name__, type(PermissionError("p")).__name__)
for name in ("BlockingIOError", "ChildProcessError", "ConnectionError", "BrokenPipeError", "ConnectionAbortedError", "ConnectionRefusedError", "ConnectionResetError", "FileExistsError", "FileNotFoundError", "InterruptedError", "IsADirectoryError", "NotADirectoryError", "PermissionError", "ProcessLookupError", "TimeoutError"):
    made = eval(name)
    print(name, issubclass(made, OSError), made.__mro__[1].__name__)
for build in (
    lambda: OSError(2, "msg"),
    lambda: OSError(2, "msg", "file"),
    lambda: OSError(13, "denied", "a", 0, "b"),
    lambda: OSError("text"),
    lambda: OSError(),
    lambda: OSError(2, "m", "f", 9),
    lambda: FileNotFoundError(2, "m"),
    lambda: OSError(1, 2, 3, 4, 5, 6),
):
    error = build()
    print(type(error).__name__, error.args, error.errno, error.strerror, error.filename, error.filename2, str(error), isinstance(error, OSError))
# It names a file only when it is given one: with none, every argument is
# kept, and the number and the message are shown whatever they are.
for arguments in (
    (2, "missing", None), (2, "missing", None, None), (2, "missing", None, None, None),
    (2, "missing", None, 5, "b"), (2, "missing", "a", None, None), (2, "missing", "a", 5, None),
    (2, "missing", 0), (2, "missing", ""), (2, "missing", None, 5), (2, None), (None, "m"),
    (None, None, None),
):
    error = OSError(*arguments)
    print(arguments, type(error).__name__, error.args, error.errno, error.strerror, repr(error.filename), error.filename2, "|", error)
# It shows what it holds, the number and the message it was given or has
# been set since, and not what its arguments are at the time.
def edited(build, edit):
    error = build()
    edit(error)
    return "%r | %s | %r %r %r %r" % (error.args, error, error.errno, error.strerror, error.filename, error.filename2)


def set_args(value):
    def edit(error):
        error.args = value
    return edit


def set_field(name, value):
    def edit(error):
        setattr(error, name, value)
    return edit


def set_both(error):
    error.errno = 5
    error.strerror = "s"


print(edited(lambda: OSError(2, "missing"), set_args(())))
print(edited(lambda: OSError(2, "missing"), set_args((1, 2, 3))))
print(edited(lambda: OSError(2, "missing", "f"), set_args(("x",))))
print(edited(lambda: OSError("only"), set_args((2, "missing"))))
print(edited(lambda: OSError(), set_args((2, "missing"))))
print(edited(lambda: OSError(2, "missing"), set_field("errno", None)))
print(edited(lambda: OSError(2, "missing"), set_field("strerror", None)))
print(edited(lambda: OSError(2, "missing"), set_field("errno", 13)))
print(edited(lambda: OSError(2, "missing"), set_field("filename", "late")))
print(edited(lambda: OSError(2, "missing", "f"), set_field("filename", None)))
print(edited(lambda: OSError(2, "missing", "f"), set_field("filename2", "g")))
print(edited(lambda: OSError(2, "missing"), set_field("filename2", "g")))
print(edited(lambda: OSError("only"), set_field("errno", 5)))
print(edited(lambda: OSError("only"), set_field("strerror", "s")))
print(edited(lambda: OSError("only"), set_both))
print(edited(lambda: OSError(), set_both))
print(edited(lambda: OSError(2, "missing"), lambda error: delattr(error, "errno")))
print(edited(lambda: OSError(2, "missing", "f"), lambda error: delattr(error, "filename")))
print(edited(lambda: FileNotFoundError(2, "missing", "f"), set_args(())))
print(edited(lambda: FileNotFoundError("just text"), set_args(())))
# A BlockingIOError's third argument is a count when it is a number.
for build in (
    lambda: BlockingIOError(11, "m", 5),
    lambda: OSError(11, "m", 5),
    lambda: BlockingIOError(11, "m", "f"),
    lambda: BlockingIOError(11, "m", True),
    lambda: OSError(2, "m", 5),
    lambda: BlockingIOError(11, "m"),
    lambda: BlockingIOError(11, "m", 5, None, "g"),
):
    error = build()
    print(type(error).__name__, error.args, error.errno, error.strerror, repr(error.filename), repr(error.filename2), getattr(error, "characters_written", "unset"), "|", error)


# An exception has the arguments it was made with, whatever its own
# constructor does with them; an OSError's are its constructor's to keep.
class Plain(Exception):
    def __init__(self, text):
        self.text = text


class Two(Exception):
    def __init__(self, a, b=2):
        self.a = a


class Keyed(Exception):
    def __init__(self, a, *, k=None):
        self.a = a


class Os(OSError):
    def __init__(self, text):
        self.text = text


class Passing(OSError):
    def __init__(self, number, text):
        super().__init__(number, text, "file")
        self.more = 1


class Key(KeyError):
    def __init__(self, text):
        self.text = text


class Stop(StopIteration):
    def __init__(self, text):
        self.text = text


class Exit(SystemExit):
    def __init__(self, text):
        self.text = text


class Supered(Exception):
    def __init__(self, text):
        super().__init__("super: " + text)
        self.text = text


class New(Exception):
    def __new__(cls, *args):
        return super().__new__(cls, "from new")

    def __init__(self, text):
        pass


for made in (Plain("t"), Two(1), Two(1, 5), Keyed(1, k=2), Os("t"), Os(2), Passing(2, "m"), Key("k"), Supered("t"), New("t")):
    print(type(made).__name__, repr(made), made.args, "|", str(made), "|")
try:
    raise Plain("raised")
except Plain as error:
    print(error.args, str(error), error.text)
print(Stop("s").args, Stop("s").value, Exit("s").args, Exit("s").code)
print(Os("t").errno, Os("t").strerror, Os("t").filename, Passing(2, "m").filename, type(Passing(2, "m")).__name__)



# A built-in exception class makes objects of itself and of what derives
# from it, and an OSError is made by OSError and its own.
class Ordinary:
    pass


class MineOs(OSError):
    pass


for label, make in (
    ("BaseException.__new__(Ordinary)", lambda: BaseException.__new__(Ordinary, "x")),
    ("Exception.__new__(Ordinary)", lambda: Exception.__new__(Ordinary, "x")),
    ("BaseException.__new__(5)", lambda: BaseException.__new__(5)),
    ("BaseException.__new__()", lambda: BaseException.__new__()),
    ("BaseException.__new__(Plain)", lambda: BaseException.__new__(Plain, "x")),
    ("Exception.__new__(ValueError)", lambda: Exception.__new__(ValueError, "x", "y")),
    ("ValueError.__new__(Plain)", lambda: ValueError.__new__(Plain, "x")),
    ("ValueError.__new__(KeyError)", lambda: ValueError.__new__(KeyError, "x")),
    ("LookupError.__new__(KeyError)", lambda: LookupError.__new__(KeyError, "x")),
    ("KeyError.__new__(IndexError)", lambda: KeyError.__new__(IndexError, "x")),
    ("NameError.__new__(ValueError)", lambda: NameError.__new__(ValueError, "x")),
    ("StopIteration.__new__(ValueError)", lambda: StopIteration.__new__(ValueError, "x")),
    ("SystemExit.__new__(KeyboardInterrupt)", lambda: SystemExit.__new__(KeyboardInterrupt, "x")),
    ("KeyboardInterrupt.__new__(SystemExit)", lambda: KeyboardInterrupt.__new__(SystemExit, "x")),
    ("BaseException.__new__(OSError)", lambda: BaseException.__new__(OSError, "x")),
    ("Exception.__new__(MineOs)", lambda: Exception.__new__(MineOs, "x")),
    ("OSError.__new__(MineOs)", lambda: OSError.__new__(MineOs, "x")),
    ("OSError.__new__(OSError)", lambda: OSError.__new__(OSError, 2, "m")),
    ("OSError.__new__(Os)", lambda: OSError.__new__(Os, 2, "m")),
    ("FileNotFoundError.__new__(OSError)", lambda: FileNotFoundError.__new__(OSError, 2, "m")),
    ("OSError.__new__(Ordinary)", lambda: OSError.__new__(Ordinary, "x")),
    ("OSError.__new__(Plain)", lambda: OSError.__new__(Plain, "x")),
    ("Plain.__new__(Plain)", lambda: Plain.__new__(Plain, 1, 2)),
):
    try:
        made = make()
        print(label, type(made).__name__, repr(made), made.args)
    except TypeError as error:
        print(label, "TypeError", error)


# A class is told by what it derives from, not by what it is called.
def same_names(E=Exception, O=OSError, B=BlockingIOError):
    class Exception:
        pass

    class OSError(E):
        pass

    class StopIteration(E):
        pass

    class SystemExit(E):
        pass

    class BlockingIOError(O):
        pass

    for label, make in (
        ("Exception.__new__(a class called Exception)", lambda: E.__new__(Exception, "x")),
        ("Exception.__new__(a class called OSError)", lambda: E.__new__(OSError, "x")),
        ("OSError.__new__(a class called OSError)", lambda: O.__new__(OSError, 2, "m")),
        ("OSError.__new__(a class called BlockingIOError)", lambda: O.__new__(BlockingIOError, 11, "m", 5)),
    ):
        try:
            made = make()
            print(label, type(made).__name__, repr(made), made.args)
        except TypeError as error:
            print(label, "TypeError", error)
    made = OSError(2, "missing", "file")
    print(type(made).__mro__[1].__name__, made.args, str(made), hasattr(made, "errno"))
    print(StopIteration("v").args, hasattr(StopIteration("v"), "value"), SystemExit(3).args, hasattr(SystemExit(3), "code"))
    made = BlockingIOError(11, "m", 5)
    print(made.args, made.filename, getattr(made, "characters_written", "unset"), made)
    made = O(2, "missing", "file")
    print(type(made).__name__, made.args, made)
    made = B(11, "m", 5)
    print(type(made).__name__, made.args, made.characters_written, made)


same_names()

try:
    raise OSError(2, "gone", "/x")
except FileNotFoundError as error:
    print("caught", error.errno, error.filename)
try:
    open("/no/such/directory/file")
except OSError as error:
    print(type(error).__name__, error.errno, error.filename, error)


# What is no context manager cannot be entered.
class Thing:
    pass


class Half:
    def __enter__(self):
        return 1


class Manager:
    def __enter__(self):
        print("enter")
        return "m"

    def __exit__(self, *exc):
        print("exit", exc[0])
        return False


def use(manager):
    with manager as held:
        return held


# A manager's methods are its class's, and what reading one raises is
# raised: only one that is not there makes it no manager.
class Refusing:
    def __enter__(self):
        return 1

    @property
    def __exit__(self):
        raise ValueError("no exit")


class RefusingToEnter:
    @property
    def __enter__(self):
        raise KeyError("no enter")

    def __exit__(self, *exc):
        return False


class Lacking:
    def __enter__(self):
        return 1

    @property
    def __exit__(self):
        raise AttributeError("no exit today")


class Delegating:
    def __getattr__(self, name):
        raise ValueError("asked for " + name)


class Inherited(Manager):
    pass


its_own = Thing()
its_own.__enter__ = lambda: 1
its_own.__exit__ = lambda *exc: False
for manager in (Refusing(), RefusingToEnter(), Lacking(), Delegating(), Half(), its_own, Inherited()):
    try:
        print(type(manager).__name__, use(manager))
    except Exception as error:
        print(type(manager).__name__, type(error).__name__, error)

attempt("with Thing()", lambda: use(Thing()))
attempt("with 5", lambda: use(5))
attempt("with open", lambda: use(open))
attempt("with only __enter__", lambda: use(Half()))
attempt("with a manager", lambda: use(Manager()))
attempt("with a stream", lambda: use(io.StringIO("x")).getvalue())
try:
    use(Thing())
except TypeError as error:
    print(error)

# A module's own error class.
attempt("re (", lambda: re.compile("("))
attempt("re [a", lambda: re.compile("[a"))
attempt("re *", lambda: re.sub("*", "", "x"))
attempt("re ok", lambda: re.compile("a").pattern)
print(re.error is re.PatternError, re.error.__name__, issubclass(re.error, Exception), issubclass(re.error, ValueError))
try:
    re.compile("(")
except re.error as error:
    print("caught", type(error).__name__, error.pattern, isinstance(error.msg, str))
    print(hasattr(error, "pos"), hasattr(error, "lineno"), hasattr(error, "colno"), error.args == (str(error),))
for made in (re.error("m"), re.error("m", "pat"), re.error("m", "pat", 2), re.error("m", "a\nbc", 3), re.error("m", b"a\nb\ncd", 5), re.error("m", pos=1), re.error(msg="m", pattern="p", pos=0), re.error("m", "ab", 9), re.error("m", "a\nb", 9), re.error("m", "a\nbc", -1), re.error("m", "a\nbc", -9), re.error("m", "", 0), re.error("m", "\n\n", 2), re.error("bad", "a\nb", True), re.error("bad", b"a\nb", True), re.error("bad", "ab", False), re.error(5, "ab", 1), re.error(None)):
    print(repr(made), made.msg, made.pattern, made.pos, made.lineno, made.colno, made.args, made)
attempt("re.error()", lambda: re.error())


# A pattern or a position of a class deriving from the built-in one is
# the text or the number it keeps, and the error has it as it was given.
class Text(str):
    pass


class Raw(bytes):
    pass


class Whole(int):
    pass


for made in (re.error("bad", Text("a\nb"), 1), re.error("bad", Raw(b"a\nb"), 2), re.error("bad", "a\nb", Whole(2)), re.error("bad", Text("a\nb"), Whole(3)), re.error(Text("bad"), "ab", 1), re.error("bad", bytearray(b"a\nb"), 2), re.error("bad", Other(b"a\nb"), 2), re.error("bad", Raising(b"a\nb"), 2)):
    print(repr(made), type(made.pattern).__name__, type(made.pos).__name__, made.lineno, made.colno, made)
attempt("re.error, a position of 1.5", lambda: re.error("bad", "ab", 1.5))
attempt("re.error, a position of 's'", lambda: re.error("bad", "ab", "s"))
attempt("re.error, a pattern of 5", lambda: re.error("bad", 5, 1))
attempt("re.error, a pattern of a list", lambda: re.error("bad", ["a"], 1))
attempt("re.error, a pattern of 5 and no position", lambda: re.error("bad", 5).pattern)
try:
    re.compile("(")
except ValueError:
    print("a ValueError")
except Exception:
    print("no ValueError")
attempt("struct i 's'", lambda: struct.pack("i", "s"))
attempt("struct i 1.5", lambda: struct.pack("i", 1.5))
attempt("struct f 's'", lambda: struct.pack("f", "s"))
attempt("struct d None", lambda: struct.pack("d", None))
attempt("struct e 's'", lambda: struct.pack("e", "s"))
attempt("struct ok", lambda: struct.pack("<idf", 1, 2, 3))
attempt("struct bool", lambda: struct.pack("<i", True))
attempt("struct range", lambda: struct.pack("<b", 300))
attempt("struct few", lambda: struct.pack("<ii", 1))
attempt("struct code", lambda: struct.pack("<z", 1))
attempt("struct short", lambda: struct.unpack("<i", b"ab"))
print(struct.error.__name__, issubclass(struct.error, Exception), issubclass(struct.error, ValueError))
for call in (lambda: struct.pack("i", "s"), lambda: struct.pack("f", "s")):
    try:
        call()
    except struct.error as error:
        print(error)

# What the in-memory streams start from.
attempt("StringIO(5)", lambda: io.StringIO(5))
attempt("StringIO(b's')", lambda: io.StringIO(b"s"))
attempt("StringIO(None)", lambda: repr(io.StringIO(None).getvalue()))
attempt("StringIO()", lambda: repr(io.StringIO().getvalue()))
attempt("StringIO('s')", lambda: io.StringIO("s").getvalue())
attempt("BytesIO(5)", lambda: io.BytesIO(5))
attempt("BytesIO('s')", lambda: io.BytesIO("s"))
attempt("BytesIO(None)", lambda: io.BytesIO(None).getvalue())
attempt("BytesIO(b'b')", lambda: io.BytesIO(b"b").getvalue())
attempt("BytesIO(bytearray)", lambda: io.BytesIO(bytearray(b"ba")).getvalue())
attempt("BytesIO()", lambda: io.BytesIO().getvalue())
for call in (lambda: io.StringIO(5), lambda: io.BytesIO("s")):
    try:
        call()
    except TypeError as error:
        print(error)

# The largest of nothing, and a function mapped over nothing.
attempt("map(len)", lambda: map(len))
attempt("map()", lambda: map())
attempt("max()", lambda: max())
attempt("min()", lambda: min())
attempt("max([])", lambda: max([]))
attempt("min(())", lambda: min(()))
attempt("max([], default=3)", lambda: max([], default=3))
attempt("max(1)", lambda: max(1))
attempt("max(1, 2)", lambda: max(1, 2))
attempt("min by abs", lambda: min([3, -4], key=abs))
for call in (lambda: max([]), lambda: min(), lambda: map(len)):
    try:
        call()
    except (TypeError, ValueError) as error:
        print(error)
