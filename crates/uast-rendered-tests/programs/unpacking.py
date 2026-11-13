# Taking sequences apart, and what may be raised.
def refused(take):
    try:
        take()
    except Exception as error:
        return "%s: %s" % (type(error).__name__, error)
    return "taken"
def too_few():
    a, b = [1]
def too_many():
    a, b = [1, 2, 3]
def starred_too_few():
    a, *b = []
def starred_between():
    a, *b, c = [1]
def of_text():
    a, b = "xyz"
def in_brackets():
    [a, b] = (1,)
def nested():
    (a, b), c = [1, 2], 3, 4
def in_a_loop():
    for a, b in [(1, 2, 3)]:
        pass
def of_a_dict():
    a, b = {}
def of_one():
    a, = []
def of_an_iterator():
    a, b = iter([1, 2, 3])
def in_a_comprehension():
    return [(k, v) for k, v in [(1, 2, 3)]]
def of_a_call():
    a, b = (lambda p: p)((1, 2, 3))
for take in (too_few, too_many, starred_too_few, starred_between, of_text, in_brackets, nested, in_a_loop, of_a_dict, of_one,
             of_an_iterator, in_a_comprehension, of_a_call):
    print(take.__name__, refused(take))

a, *b = [1]
c, d = "xy"
(e, f), *g = [(1, 2)]
list = None
h, i = 1, 2
j, *k = "abc"
print(a, b, c, d, e, f, g, h, i, j, k)
del list
for line in ("k=v", "no equals", "a=b=c"):
    try:
        key, value = line.split("=")
        print(key, value)
    except ValueError as error:
        print("ValueError", error)

# Only exceptions are raised.
class Plain:
    pass
def a_number():
    raise 5
def some_text():
    raise "text"
def nothing():
    raise None
def a_class():
    raise Plain
def an_object():
    raise Plain()
def a_cause():
    raise ValueError from 5
def a_key():
    raise KeyError("k")
def a_made_class():
    raise type("Made", (Exception,), {})("m")
for take in (a_number, some_text, nothing, a_class, an_object, a_cause, a_key, a_made_class):
    print(take.__name__, refused(take))
try:
    try:
        raise 5
    except BaseException as error:
        print("caught", type(error).__name__)
        raise
except TypeError as error:
    print("again", error)

# Whole numbers in other bases.
print(int("ff", 16), int("0x1f", 0), int("z", 36), int("-101", 2), int(" 12 "), int("1_000"))
for base in (1, 37, -2, 99):
    try:
        int("12", base)
    except ValueError as error:
        print("ValueError", error)

# `int()` of an object: its class's `__int__`, the number an object of a
# class deriving from a number keeps, `__index__`, the text one deriving
# from `str` keeps; what `__int__` and `__index__` give must be an int.
class Whole(int):
    pass
class Disabled(int):
    __int__ = None
class DisabledText(str):
    __int__ = None
class TextIndex:
    def __index__(self):
        return "12"
class WholeIndex:
    def __index__(self):
        return Whole(3)
class FlagIndex:
    def __index__(self):
        return True
class TextInt:
    def __int__(self):
        return "x"
class WholeInt:
    def __int__(self):
        return Whole(4)
class FlagInt:
    def __int__(self):
        return True
class Both:
    def __int__(self):
        return 1
    def __index__(self):
        return 2
class IndexOnly(int):
    def __index__(self):
        return 9
class Text(str):
    pass
class TextWithIndex(str):
    def __index__(self):
        return 8
class Real(float):
    pass
class Unnumbered:
    pass
class Called:
    __int__ = staticmethod(lambda: 6)
class OfItsClass:
    @classmethod
    def __int__(cls):
        return 7
class Given:
    def __init__(self):
        self.__int__ = lambda: 5
def whole(value):
    try:
        got = int(value)
        return got, type(got).__name__
    except TypeError as error:
        # A member that is `None` is called, and how that fails is not
        # worded here as CPython words it.
        return "TypeError", None if "callable" in str(error) or "called" in str(error) else str(error)
    except ValueError as error:
        return "ValueError", str(error)
print(whole(Whole(3)), whole(Disabled(5)), whole(DisabledText("5")), whole(Both()), whole(IndexOnly(4)))
print(whole(TextIndex()), whole(WholeIndex()), whole(FlagIndex()))
print(whole(TextInt()), whole(WholeInt()), whole(FlagInt()))
print(whole(Text(" 12 ")), whole(TextWithIndex("12")), whole(Real(2.9)), whole(Called()), whole(OfItsClass()))
print(whole(Unnumbered()), whole(Given()), whole(Text("x")))
