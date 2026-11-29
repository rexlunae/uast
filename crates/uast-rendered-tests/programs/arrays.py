# Arrays as CPython makes, copies, pickles and combines them: set up in
# __new__, so a class deriving from array need not ask for it; type code
# and item size read only; copies, slices, sums and products plain arrays;
# pickled in machine formats; and the operators and their errors.
import array, copy, pickle, re


def say(label, f):
    try:
        print(label, repr(f()))
    except Exception as e:
        print(label, type(e).__name__, e)


def named(value):
    # A class or function by its name, so that what is printed does not
    # depend on how each is shown.
    if isinstance(value, tuple):
        return tuple(named(v) for v in value)
    if isinstance(value, type) or callable(value):
        return value.__name__
    return value


# made
for args in [("BB",), (1,), ("z",), ("",), (None,), ("B", "abc"), ("B", 3),
             ("B", None), ("d", [1, 2.5]), ("b", [300]), ("B", b"ab"),
             ("H", array.array("H", [1, 2])), ("B", [], 1), ()]:
    say("made %r" % (args,), lambda: array.array(*args))
say("keywords", lambda: array.array("B", initializer=[1]))
say("type code as bytes", lambda: array.array(b"B"))
class Letter(str):
    pass
say("type code of a str class", lambda: (lambda x: (x, type(x.typecode).__name__, x.itemsize))(array.array(Letter("h"), [1])))

class A(array.array):
    pass
class Own(array.array):
    def __init__(self, *given):
        self._items = "mine"
        self.typecode_note = 1
class Fresh(array.array):
    def __new__(cls, *given):
        return super().__new__(cls, "i", [7])
a = A("B", b"abc")
o = Own("B", b"abc")
say("subclass", lambda: (a, type(a).__name__, vars(a)))
say("own init", lambda: (o, o._items, sorted(vars(o)), o.tolist(), bytes(o), len(o)))
say("own new", lambda: (Fresh("B", b"xyz"), Fresh().tolist()))
say("made again", lambda: (lambda x: (x.__init__("i", [5]), x)[1])(array.array("B", [1])))
say("new of a subclass", lambda: (array.array.__new__(A, "B", b"ab"), type(array.array.__new__(A, "B")).__name__))
say("new of no array", lambda: array.array.__new__(int, "B"))
say("typecode read only", lambda: setattr(a, "typecode", "b"))
say("itemsize read only", lambda: setattr(a, "itemsize", 2))
say("typecode not deleted", lambda: delattr(a, "typecode"))
say("read", lambda: (a.typecode, a.itemsize, array.array("d").itemsize, array.array("h").itemsize))
say("in dir", lambda: [n for n in ("typecode", "itemsize", "_items") if n in dir(a)])

# copied and pickled
say("machine formats", lambda: {c: array.array(c).__reduce_ex__(3)[1][2] for c in "bBhHiIlLqQfd"})
say("reduce 0", lambda: named(array.array("B", b"ab").__reduce_ex__(0)))
say("reduce 2", lambda: named(array.array("d", [1.5]).__reduce_ex__(2)))
say("reduce 4", lambda: named(array.array("h", [1, -2]).__reduce_ex__(4)))
say("reduce empty", lambda: named(array.array("B").__reduce_ex__(4)))
say("reduce subclass", lambda: named(a.__reduce_ex__(4)))
say("reduce subclass 2", lambda: named(o.__reduce_ex__(2)))
for p in range(pickle.HIGHEST_PROTOCOL + 1):
    say("pickled %d" % p, lambda: (lambda b: (type(b).__name__, b, vars(b)))(pickle.loads(pickle.dumps(o, p))))
def round_trips(code):
    # One array of `code` pickled with every protocol and loaded back.
    values = [-1, 2] if code in "bhilq" else [1.5, -2.25] if code in "fd" else [1, 2]
    a = array.array(code, values)
    back = [pickle.loads(pickle.dumps(a, p)) for p in range(pickle.HIGHEST_PROTOCOL + 1)]
    return [b.typecode for b in back] == [code] * len(back), all(b == a for b in back), back[0]
for code in "bBhHiIlLqQfd":
    say("pickled plain " + code, lambda: round_trips(code))
say("copy", lambda: (lambda c: (type(c).__name__, c))(copy.copy(o)))
say("deepcopy", lambda: (lambda c: (type(c).__name__, c))(copy.deepcopy(o)))
say("copy methods", lambda: (a.__copy__(), a.__deepcopy__({}), type(o.__copy__()).__name__, type(o.__deepcopy__({})).__name__))
say("deepcopy no memo", lambda: array.array.__deepcopy__(a))
say("slice of subclass", lambda: type(a[1:]).__name__)
say("sum of subclass", lambda: type(a + a).__name__)
say("product of subclass", lambda: type(a * 2).__name__)

r = array._array_reconstructor
say("rebuild", lambda: r(array.array, "h", 5, b"\x00\x01\xff\xfe"))
say("rebuild sub", lambda: (lambda x: (type(x).__name__, x))(r(A, "B", 0, b"ab")))
say("rebuild float", lambda: r(array.array, "d", 15, b"\x3f\xf8\x00\x00\x00\x00\x00\x00"))
say("rebuild bad type", lambda: r(1, "B", 0, b""))
say("rebuild not array", lambda: r(int, "B", 0, b""))
say("rebuild bad code", lambda: r(array.array, "z", 0, b""))
say("rebuild bad format", lambda: r(array.array, "B", 99, b""))
say("rebuild no bytes", lambda: r(array.array, "B", 0, "ab"))
say("rebuild odd length", lambda: r(array.array, "h", 4, b"abc"))
say("rebuild narrow", lambda: r(array.array, "b", 8, b"\x01\x00\x00\x00"))
say("rebuild overflow", lambda: r(array.array, "b", 8, b"\x00\x01\x00\x00"))
say("rebuild unsigned into signed", lambda: r(array.array, "q", 10, b"\xff" * 8))
say("rebuild named", lambda: (r.__module__, r.__name__))

# searched: a subclass's own `_items` is not its items
found = re.finditer(b".", o)
say("searched", lambda: (next(found).group(), [m.group() for m in found]))
# a copy is an array of its own while either is searched
def through_copy(how):
    x = Own("B", b"abab")
    c = how(x)
    over_x = re.finditer(b"b", x)
    over_c = re.finditer(b"b", c)
    first = next(over_x).span(), next(over_c).span()
    c[3] = ord("x")
    x[1] = ord("y")
    return (first, [m.span() for m in over_x], [m.span() for m in over_c],
            x.tobytes(), c.tobytes(), type(c).__name__)
for how in (copy.copy, copy.deepcopy, lambda x: x[:], lambda x: x * 1):
    say("searched while a copy changes", lambda: through_copy(how))

# combined
class N:
    def __index__(self):
        return 2
h = lambda: array.array("h", [1, 2, 3])
say("mul", lambda: (h() * 2, 2 * h(), h() * N(), h() * -1))
say("mul float", lambda: h() * 2.0)
say("rmul float", lambda: 2.0 * h())
def imul(n):
    x = h(); y = x
    y *= n
    return x, y is x
say("imul", lambda: (imul(2), imul(0)))
say("imul float", lambda: imul(1.5))
def iadd(other):
    x = h(); y = x
    y += other
    return x, y is x
say("iadd", lambda: iadd(array.array("h", [9])))
say("iadd kind", lambda: iadd(array.array("i", [9])))
say("iadd list", lambda: iadd([9]))
say("add list", lambda: h() + [9])
say("add kind", lambda: h() + array.array("i", [9]))
def delete(index):
    x = h()
    del x[index]
    return x
for label, index in (("0", 0), ("-1", -1), ("5", 5), ("0:2", slice(0, 2)),
                     ("::2", slice(None, None, 2)), ("str", "x"), ("index", N())):
    say("del " + label, lambda: delete(index))
say("ordered", lambda: (h() < array.array("h", [1, 3]), h() <= h(), h() > array.array("h", [1]), h() >= array.array("h", [2])))
say("ordered kinds", lambda: array.array("h", [1]) < array.array("d", [1.5]))
class Big:
    def __gt__(self, other):
        return True
    def __lt__(self, other):
        return False
say("ordered other", lambda: (h() < Big(), h() > Big()))
def refused(f):
    # (how the refusal names the types is not the array's to say)
    try:
        return f()
    except TypeError:
        return "TypeError"
say("ordered list", lambda: refused(lambda: h() < [1]))
say("equal kinds", lambda: (array.array("h", [1]) == array.array("d", [1.0]), array.array("h", [1]) != array.array("d", [1.0])))
say("equal list", lambda: (h() == [1, 2, 3], h() != [1, 2, 3], h() != array.array("h", [1])))
say("get index", lambda: (h()[N()], h()[-1]))
say("get str", lambda: h()["x"])
say("get out", lambda: h()[3])
say("set index", lambda: (lambda x: (x.__setitem__(N(), 7), x)[1])(h()))
say("set kind", lambda: (lambda x: x.__setitem__(slice(0, 1), array.array("i", [1])))(h()))
say("set list", lambda: (lambda x: x.__setitem__(slice(0, 1), [1]))(h()))
say("set step", lambda: (lambda x: (x.__setitem__(slice(None, None, 2), array.array("h", [8, 9])), x)[1])(h()))
say("set step size", lambda: (lambda x: x.__setitem__(slice(None, None, 2), array.array("h", [8])))(h()))
say("set self", lambda: (lambda x: (x.__setitem__(slice(1, 2), x), x)[1])(h()))
say("set out", lambda: (lambda x: x.__setitem__(3, 1))(h()))
say("buffer_info length", lambda: h().buffer_info()[1])

# what an `__index__` gives has to be a whole number
class Slicing:
    def __index__(self):
        return slice(None)
def kept_whole(f):
    x = h()
    try:
        f(x)
    except TypeError as e:
        return "TypeError", str(e), x
    return x
for label, f in (("get", lambda x: x[Slicing()]), ("set", lambda x: x.__setitem__(Slicing(), 1)),
                 ("del", lambda x: x.__delitem__(Slicing())), ("mul", lambda x: x * Slicing()),
                 ("imul", lambda x: x.__imul__(Slicing()))):
    say("index not whole, " + label, lambda: kept_whole(f))

# a slice's bounds are asked for once, and the items go where they said
class Step:
    def __init__(self):
        self.calls = 0
    def __index__(self):
        self.calls += 1
        return 2 if self.calls == 1 else 3
def stepped():
    x = array.array("h", [1, 2, 3, 4])
    step = Step()
    x[::step] = array.array("h", [8, 9])
    return x, step.calls
say("slice bounds asked once", stepped)
def stepped_back():
    x = array.array("h", [1, 2, 3, 4, 5])
    x[::-2] = array.array("h", [7, 8, 9])
    y = array.array("h", [1, 2, 3])
    y[2:0] = array.array("h", [6])
    return x, y
say("slice backwards", stepped_back)

# what changes an array while it is being extended or repeated changes
# the array that is extended or repeated
def swapped_between():
    x = array.array("h", [1])
    def given():
        yield 2
        x.byteswap()
        yield 3
    x.extend(given())
    return x
say("swapped while extended", swapped_between)
class Swap:
    def __init__(self, x):
        self.x = x
    def __index__(self):
        self.x.byteswap()
        return 2
def swapped_by_count():
    x = array.array("h", [1])
    y = x
    y *= Swap(x)
    z = array.array("h", [1])
    return x, y is x, z * Swap(z), z
say("swapped by the count", swapped_by_count)
def swapped_while_walked():
    x = array.array("h", [1, 2, 3])
    walk = iter(x)
    first = next(walk)
    x.byteswap()
    return first, list(walk)
say("swapped while walked", swapped_while_walked)
say("found", lambda: (h().count(2), h().index(3), h().index(3, 1, 3), 2 in h(), 9 in h(), "x" in h()))
say("not found", lambda: h().index(9))
say("walked", lambda: (list(iter(h())), list(reversed(h())), bool(array.array("h")), bool(h())))
