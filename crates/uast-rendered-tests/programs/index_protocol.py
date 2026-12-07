# What stands for a whole number where one is wanted, as CPython's
# `__index__` protocol has it: an object of a class deriving from int (an
# IntEnum member is one) or with an `__index__`, as a subscript, a slice
# bound, a repetition count and an integer argument; and the members of
# IntEnum, IntFlag and StrEnum as the ints and strings they are in CPython.
import copy
import enum
import http
import json
import pickle


def show(label, f):
    try:
        r = f()
        print(label, repr(r))
    except Exception as e:
        print(label, type(e).__name__, e)


class Idx:
    def __init__(self, n):
        self.n = n

    def __index__(self):
        return self.n


class Whole(int):
    pass


class Bad:
    def __index__(self):
        return "x"


class Color(enum.IntEnum):
    RED = 1
    GREEN = 2
    BLUE = enum.auto()


class Other(enum.IntEnum):
    ONE = 1


class Perm(enum.IntFlag):
    R = 4
    W = 2
    X = 1


class Mode(enum.StrEnum):
    READ = enum.auto()
    WRITE = 'w'


class Plain(enum.Flag):
    A = 1
    B = 2
    C = 4


class Shade(enum.Enum):
    DARK = 1
    LIGHT = 2


print("-- indexes")
seq = [10, 20, 30]
show("list idx", lambda: seq[Idx(1)])
show("list whole", lambda: seq[Whole(2)])
show("list enum", lambda: seq[Color.RED])
show("tuple idx", lambda: (1, 2, 3)[Idx(0)])
show("str idx", lambda: "abc"[Idx(2)])
show("bytes whole", lambda: b"abc"[Whole(1)])
show("slice idx", lambda: seq[Idx(1):Whole(3)])
show("slice enum", lambda: "abcdef"[Color.RED:Color.GREEN])
show("tuple slice", lambda: (1, 2, 3)[Idx(1):])
show("str step", lambda: "abcdef"[::Idx(2)])
show("bytes slice", lambda: b"abc"[Idx(1):])
show("range idx", lambda: list(range(Idx(3))))
show("range enum", lambda: list(range(Color.GREEN, Whole(5))))
show("range step", lambda: list(range(0, 10, Idx(3))))


def changed():
    s = [1, 2, 3]
    s[Idx(0)] = 9
    del s[Whole(1)]
    return s


show("set and del", changed)
show("list mul idx", lambda: [1] * Idx(2))
show("idx mul str", lambda: Idx(2) * "ab")
show("str mul enum", lambda: "ab" * Color.GREEN)
show("hex", lambda: hex(Idx(255)))
show("bin", lambda: bin(Color.BLUE))
show("chr", lambda: chr(Idx(65)))
show("pop", lambda: [1, 2].pop(Idx(0)))
show("insert", lambda: (lambda l: (l.insert(Idx(1), 9), l)[1])([1, 2]))
show("str index", lambda: "abc".index("b", Idx(1)))
show("round", lambda: round(2.567, Idx(1)))
show("bytes of idx", lambda: bytes(Idx(2)))

print("-- what is no index")
show("float index", lambda: seq[1.5])
show("object index", lambda: seq[object()])
show("bad index", lambda: seq[Bad()])
show("bad slice", lambda: seq[Bad():])
show("float slice", lambda: seq[1.5:])
show("object slice", lambda: seq[object():])
show("range float", lambda: range(1.5))
show("range object", lambda: range(object()))
show("range bad", lambda: range(Bad()))
show("mul bad", lambda: [1] * Bad())
show("mul float", lambda: [1] * 1.5)

print("-- int enums")
show("add", lambda: Color.RED + 1)
show("radd", lambda: 1 + Color.GREEN)
show("eq", lambda: Color.RED == 1)
show("type", lambda: type(Color.RED + 1).__name__)
show("neg", lambda: -Color.GREEN)
show("isinstance", lambda: (isinstance(Color.RED, int), isinstance(Color.RED, Color)))
show("issubclass", lambda: issubclass(Color, int))
show("int", lambda: int(Color.BLUE))
show("float", lambda: float(Color.BLUE))
show("mul float", lambda: Color.RED * 1.5)
show("divmod", lambda: divmod(Color.BLUE, 2))
show("percent", lambda: "%d %s %r" % (Color.RED, Color.RED, Color.RED))
show("format", lambda: f"{Color.RED} {Color.RED:03d} {Color.RED:>4}|{Color.RED:x}")
show("str", lambda: (str(Color.RED), "{}".format(Color.RED)))
show("repr", lambda: repr(Color.RED))
show("hash", lambda: hash(Color.RED) == hash(1))
show("key", lambda: {1: 'one'}[Color.RED])
show("cross eq", lambda: Color.RED == Other.ONE)
show("cross key", lambda: {Color.RED: 'x'}[Other.ONE])
show("lt", lambda: Color.RED < 2)
show("sorted", lambda: sorted([3, Color.GREEN, 1, Color.RED]))
show("max sum", lambda: (max(Color), sum(Color)))
show("bool", lambda: bool(Color.RED))
show("value name", lambda: (Color.RED.value, Color.RED.name, Color.BLUE.value))
show("by value", lambda: Color(2))
show("is", lambda: Color(1) is Color.RED)
show("by name", lambda: Color['GREEN'])
show("bad value", lambda: Color(7))
show("in", lambda: Color.RED in Color)
show("list", lambda: list(Color))
show("len", lambda: len(Color))
show("members", lambda: list(Color.__members__))
show("json", lambda: json.dumps({"c": Color.RED}))
show("pickle", lambda: pickle.loads(pickle.dumps(Color.GREEN)) is Color.GREEN)
show("copy", lambda: copy.copy(Color.GREEN) is Color.GREEN)
show("deepcopy", lambda: copy.deepcopy([Color.GREEN])[0] is Color.GREEN)

print("-- int flags")
show("or", lambda: Perm.R | Perm.W)
show("and", lambda: (Perm.R | Perm.W) & Perm.W)
show("xor", lambda: Perm.R ^ Perm.W)
show("inv", lambda: ~Perm.R)
show("inv combo", lambda: ~(Perm.R | Perm.W))
show("int or", lambda: Perm.R | 1)
show("ror", lambda: 1 | Perm.R)
show("and int", lambda: Perm.R & 6)
show("type", lambda: type(Perm.R | 1).__name__)
show("in", lambda: Perm.R in (Perm.R | Perm.W))
show("int", lambda: int(Perm.R | Perm.X))
show("zero", lambda: (Perm(0), bool(Perm(0))))
show("all", lambda: Perm.R | Perm.W | Perm.X)
show("list", lambda: list(Perm))
show("isinstance", lambda: isinstance(Perm.R, int))
show("add", lambda: Perm.R + 1)
show("eq", lambda: Perm.R == 4)
show("str", lambda: (str(Perm.R | Perm.W), f"{Perm.R | Perm.W}"))
show("repr", lambda: repr(Perm.R | Perm.W))
show("hex", lambda: hex(Perm.R | Perm.X))
show("pickle", lambda: pickle.loads(pickle.dumps(Perm.R | Perm.W)))

print("-- string enums")
show("member", lambda: (Mode.READ, str(Mode.READ), Mode.READ == 'read'))
show("methods", lambda: Mode.WRITE.upper())
show("add", lambda: Mode.WRITE + 'x')
show("json", lambda: json.dumps([Mode.WRITE, Color.RED]))
show("key", lambda: {'w': 1}[Mode.WRITE])
show("isinstance", lambda: isinstance(Mode.WRITE, str))
show("format", lambda: f"{Mode.WRITE}!{Mode.WRITE:>3}")
show("by value", lambda: Mode('w'))
show("pickle", lambda: pickle.loads(pickle.dumps(Mode.READ)) is Mode.READ)

print("-- other enums")
show("flag or", lambda: Plain.A | Plain.B)
show("flag inv", lambda: ~Plain.A)
show("flag str", lambda: str(Plain.A | Plain.C))
show("flag int or", lambda: Plain.A | 1)
show("flag bool", lambda: bool(Plain.A & Plain.B))
show("enum", lambda: (str(Shade.DARK), repr(Shade.DARK), Shade(2), Shade['DARK']))
show("enum eq", lambda: Shade.DARK == 1)
show("enum format", lambda: f"{Shade.DARK}")
show("enum key", lambda: {Shade.DARK: 1}[Shade.DARK])
show("http status", lambda: (http.HTTPStatus.OK == 200, http.HTTPStatus(404).phrase))
show("http status int", lambda: int(http.HTTPStatus.NOT_FOUND))
show("http status str", lambda: (str(http.HTTPStatus.OK), repr(http.HTTPStatus.OK)))
show("http method", lambda: (http.HTTPMethod.GET, str(http.HTTPMethod.GET)))
show("http method eq", lambda: http.HTTPMethod.GET == 'GET')
