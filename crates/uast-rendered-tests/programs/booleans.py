import collections
import json
import operator

# A boolean is the number 1 or 0 wherever numbers are compared.
print(True == 1, 1 == True, False == 0, True == 1.0, 0.0 == False, True != 1, True == 2, False == 1)
print(True == "1", True == None, False == "", False == [], True == (1,), None == False)
print([True] == [1], (False,) == (0,), [True, 2] == [1, 2.0], {"a": True} == {"a": 1}, [[True]] == [[1.0]])
print(True < 2, 1 <= True, False < True, (True,) < (2,), [True, 0] < [1, 1], max(True, 2), min(True, 0), max(True, 1), max(1, True))
print(sum([True, True, False]), True + True, True * 3, 3 - True, -True, +True, True / 2, True // 1, True % 2, True ** 2, divmod(True, 1), abs(True))
print(int(True), float(False), str(True), repr(1 == 1), bool(1) is True, isinstance(True, int), type(True + 1).__name__, type(True).__name__)

# In sequences.
print([1, True, 1.0].count(1), (0, False, 0.0).count(False), [0, False].index(False), [2, True].index(1), True in [1], 1 in (True,), False in [0.0], True in [2])
flags = [False, True, 1, 0]
flags.remove(1)
print(flags, [10, 20][True], "ab"[False], (5, 6)[True], sorted([1, True, 0, False]), sorted([True, 0, 2, False]))

# As keys: equal numbers are one key, and the key first set stays.
d = {0: "zero", 1: "one"}
print(d[True], d[False], d.get(True), True in d, {True: "t"}[1], {True: "t", 1: "one", 1.0: "float"})
d = {1: "a"}
d[True] = "c"
print(d, {1: "a", True: "c"}, True in {1: "a"}, {True: 1}[1], {1.0: "x"}[True], {False: "f"}.get(0.0))
d = {1: "a"}
d.update({True: "c"})
print(d, dict([(1, "a"), (True, "c")]), {**{1: "a"}, **{True: "c"}}, {True: "a"} | {1: "b"}, {1: "a"} | {True: "b"})
d = {True: "a", 2: "b"}
del d[1]
print(d, d.pop(2.0), d, {True: "a"} == {1: "a"}, {1.0: "a"} == {True: "a"}, {True: "a"} == {1: "b"})
print(dict.fromkeys([True, 1, 1.0, 0, False]), list(dict.fromkeys([0, False, 1, True])), {(1, True): "a"}[(True, 1)], {(0, (1,)): "n"}[(False, (True,))])
d = {}
d.setdefault(True, []).append(1)
d.setdefault(1, []).append(2)
print(d, collections.Counter([True, 1, 1.0, 0, False]), collections.OrderedDict([(True, 1), (1, 2)]))
dd = collections.defaultdict(list)
dd[1].append("a")
dd[True].append("b")
print(dict(dd), hash(True) == hash(1), hash(False) == hash(0), hash(1.0) == hash(True))

# In sets.
print({1, True, 1.0}, {True, 1}, {True} == {1}, len({0, False, 0.0}), True in {1}, 1 in {True}, {False} == {0.0})
print({True} | {1}, {1} | {True}, {1, 2} - {True}, {True, 2} & {True, 3}, {True}.issubset({1}), {1, 2}.issuperset({True}), {True} ^ {1}, frozenset([True]) == frozenset([1]))
seen = set()
seen.add(1)
seen.add(True)
seen.discard(1.0)
print(seen, {frozenset([True]): "a"}[frozenset([1])])

# Operators of two booleans.
print(True & False, True | False, True ^ True, True ^ False, True & 1, True | 0, True ^ 1, ~True, True << 2, True >> 1, not True)
print(type(True & True).__name__, type(True | 0).__name__, type(False ^ True).__name__, True and 1, 0 or False, True is True)
flag = True
flag &= False
print(flag, type(flag).__name__)
flag |= True
flag ^= False
print(flag, type(flag).__name__)
flag += 1
print(flag, type(flag).__name__)

# As counts and positions.
print("x" * True, "x" * False, [1] * True, [1] * False, b"x" * True, True * "ab", False * [1, 2], (1, 2) * True)
print((1, 2) * 2, 2 * (1,), () * 5, (1,) * 0, (1, 2) * -1, ((1,), [2]) * 2, "ab" * 2, b"ab" * 2)
print([1, 2, 3] * 3, (1, 2, 3) * 3, "h\u00e9\u20ac" * 3, b"abc" * 3, 3 * [[1], "a"])
pair = (1, 2)
pair *= 2
print(pair, list(range(True + 1)), "abc"[True:], [1, 2, 3][:True], "%d %s %r" % (True, True, False), f"{True:d} {True} {False!r} {True:>5}")


# A count no size holds is an OverflowError whatever is repeated, a result
# there is no room for is a MemoryError, and nothing repeated is nothing.
def repeated(make):
    try:
        return len(make())
    except (MemoryError, OverflowError) as error:
        return type(error).__name__
print(repeated(lambda: [0] * 10**13), repeated(lambda: (0,) * 10**13), repeated(lambda: "ab" * 10**15), repeated(lambda: b"ab" * 10**15))
print(repeated(lambda: [0] * 10**30), repeated(lambda: () * 10**30), repeated(lambda: "" * 10**30), repeated(lambda: [1] * -10**30), repeated(lambda: 10**30 * (1,)))
print(repeated(lambda: [] * 10**13), repeated(lambda: () * 10**15), repeated(lambda: "" * 10**18), repeated(lambda: b"" * 10**18), repeated(lambda: [1, 2] * -5), repeated(lambda: (1,) * 0))
print(issubclass(MemoryError, Exception), MemoryError.__mro__[1].__name__)
try:
    raise MemoryError("none left")
except MemoryError as error:
    print(type(error).__name__, error)
row = [0]
try:
    row *= 10**13
except MemoryError:
    print("MemoryError", row)

# `operator.index`: the int a whole number is, or what `__index__` gives.
class Whole(int):
    def __int__(self):
        return 0
class Position:
    def __index__(self):
        return 2
class Flag:
    def __index__(self):
        return True
class Text:
    def __index__(self):
        return "2"
for value in (True, 3, Whole(4), Position(), Flag()):
    print(operator.index(value), type(operator.index(value)).__name__)
for value in (2.5, "2", None, Text()):
    try:
        operator.index(value)
    except TypeError as error:
        print("TypeError", error)

# `__index__` is found on the class and bound as the class has it: a static
# or class method takes no object, and the object's own attribute is not it.
class Static:
    @staticmethod
    def __index__():
        return 5
class OfItsClass:
    @classmethod
    def __index__(cls):
        return len(cls.__name__)
class Inherited(Position):
    pass
class Given:
    __index__ = property(lambda self: lambda: 8)
class Wide:
    def __index__(self):
        return 10 ** 30
class OnTheObject:
    pass
class Disabled(Position):
    __index__ = None
class Raising:
    def __index__(self):
        raise ValueError("no position")
on_the_object = OnTheObject()
on_the_object.__index__ = lambda: 9
print(operator.index(Static()), operator.index(OfItsClass()), operator.index(Inherited()), operator.index(Given()), operator.index(Wide()))
try:
    operator.index(on_the_object)
except TypeError as error:
    print("TypeError", error)
for value in (Disabled(), Raising()):
    try:
        operator.index(value)
    except (TypeError, ValueError) as error:
        print(type(value).__name__, type(error).__name__)
# It takes one object, by position.
for call in (lambda: operator.index(), lambda: operator.index(4, 5), lambda: operator.index(*[1, 2, 3]), lambda: operator.index(a=4), lambda: operator.index(4, typo=True)):
    try:
        print(call())
    except TypeError as error:
        print("TypeError", error)

# Written as they were given.
print(json.dumps({True: 1, 2: "x", False: [True, 1]}), json.dumps([True, 1, 1.0]), json.loads("[true, 1]"), json.loads("[true, 1]") == [1, True])
print(str(True), [True, 1], (1, True), {True: False}, {1: True}, repr({True}), {1.0: 1})
