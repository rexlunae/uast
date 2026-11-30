# What answers an operator once the operands' own methods have declined:
# the operator of a built-in type an operand is, or extends when its class
# says nothing itself of that side, as CPython's type slots do. A class
# that declines `__add__` has given up its base's `+`; an int's operators
# take no float, and a float's take an int; a sequence concatenates from
# the left only. Also `!=` asking `__eq__` only of a side with no `__ne__`,
# a class defining `__eq__` without `__hash__` having no hash (as a key,
# and once a metaclass has had its namespace), unary operators of int and
# float subclasses and through `__pos__`, and `%` asking a `str` subclass
# on the right first.


def show(label, f):
    try:
        r = f()
        print(label, repr(r), type(r).__name__)
    except Exception as e:
        print(label, type(e).__name__, e)


print("-- a declined method gives up its base's operator")


class DeclinedStr(str):
    def __add__(self, other):
        return NotImplemented

    def __mul__(self, other):
        return NotImplemented


class DeclinedList(list):
    def __add__(self, other):
        return NotImplemented


class DeclinedTuple(tuple):
    def __add__(self, other):
        return NotImplemented


class DeclinedInt(int):
    def __add__(self, other):
        return NotImplemented


class DeclinedFloat(float):
    def __mul__(self, other):
        return NotImplemented


class DeclinedDict(dict):
    def __or__(self, other):
        return NotImplemented


class DeclinedRight(str):
    def __radd__(self, other):
        return NotImplemented


show("str add", lambda: DeclinedStr('a') + 'b')
show("str mul", lambda: DeclinedStr('a') * 2)
show("str rmul", lambda: 2 * DeclinedStr('a'))
show("list add", lambda: DeclinedList([1]) + [2])
show("tuple add", lambda: DeclinedTuple((1,)) + (2,))
show("tuple radd", lambda: (2,) + DeclinedTuple((1,)))
show("int add", lambda: DeclinedInt(1) + 2)
show("int radd", lambda: 2 + DeclinedInt(1))
show("int add same", lambda: DeclinedInt(1) + DeclinedInt(2))
show("int add float", lambda: DeclinedInt(1) + 2.5)
show("float mul int", lambda: DeclinedFloat(1.5) * 2)
show("dict or", lambda: DeclinedDict(a=1) | {'b': 2})
show("str radd", lambda: 'a' + DeclinedRight('b'))

print("-- a built-in on the left answers before an unrelated right class")


class Whole(int):
    pass


class WholeRight(int):
    def __radd__(self, other):
        return "right"


class Sub(Whole):
    def __radd__(self, other):
        return "sub right"


class Ordered(float):
    def __gt__(self, other):
        return "ordered"


show("int sub left", lambda: Whole(1) + WholeRight(2))
show("int left", lambda: 1 + WholeRight(2))
show("bool left", lambda: True + WholeRight(2))
show("float left", lambda: 2.5 + WholeRight(2))
show("subclass right", lambda: Whole(1) + Sub(2))
show("float lt", lambda: 2.5 < Ordered(1.0))
show("int lt", lambda: 1 < Ordered(1.0))

print("-- built-in subclasses that say nothing")


class Ident(str):
    pass


class Number(int):
    pass


class Real(float):
    pass


class Pairs(dict):
    pass


class Group(set):
    pass


class Items(list):
    pass


class Radd:
    def __radd__(self, other):
        return 'radd'

    def __rmul__(self, other):
        return 'rmul'


show("ident eq", lambda: Ident('a') == 'a')
show("ident ne", lambda: Ident('a') != 'b')
show("ident lt", lambda: Ident('a') < 'b')
show("ident add", lambda: Ident('a') + 'b')
show("str add ident", lambda: 'b' + Ident('a'))
show("ident key", lambda: {Ident('a'): 1}['a'])
show("ident mod", lambda: Ident('%s!') % 'x')
show("ident rmul", lambda: 2 * Ident('ab'))
show("ident add int", lambda: Ident('a') + 1)
show("number eq real", lambda: Number(1) == 1.0)
show("number lt real", lambda: Number(1) < 1.5)
show("number eq str", lambda: Number(1) == 'a')
show("number lt str", lambda: Number(1) < 'a')
show("number add none", lambda: Number(1) + None)
show("number div", lambda: Number(7) / 2)
show("real add number", lambda: Real(1.5) + Number(2))
show("pairs or", lambda: Pairs(a=1) | {'b': 2})
show("dict or pairs", lambda: {'b': 2} | Pairs(a=1))
show("group or", lambda: sorted(Group({1}) | {2}))
show("group lt", lambda: Group({1}) < {1, 2})
show("items add", lambda: Items([1]) + [2])
show("items mul", lambda: Items([1]) * 2)
show("items eq tuple", lambda: Items([1]) == (1,))
show("number add radd", lambda: Number(1) + Radd())
show("items add radd", lambda: Items([1]) + Radd())
show("list add radd", lambda: [1] + Radd())
show("str mul rmul", lambda: 'a' * Radd())
show("ident add radd", lambda: Ident('a') + Radd())

print("-- augmented assignment")
items = Items([1])
items += [2]
items *= 2
show("items changed", lambda: items)
text = Ident('%s?')
text %= 'x'
show("ident formatted", lambda: text)
number = DeclinedInt(1)
number += 1
show("declined int changed", lambda: number)


class DeclinedItems(list):
    def __add__(self, other):
        return NotImplemented

    def __mul__(self, other):
        return NotImplemented


declined = DeclinedItems([1])
declined += [2]
declined *= 2
show("declined list changed", lambda: declined)

print("-- != and __eq__")


class OwnNe:
    def __eq__(self, other):
        print("eq asked")
        return True

    def __ne__(self, other):
        return NotImplemented


class EqOnly:
    def __eq__(self, other):
        return NotImplemented


class StrEq(str):
    def __eq__(self, other):
        return True


class IntEq(int):
    def __eq__(self, other):
        return NotImplemented


own = OwnNe()
show("ne declined same", lambda: own != own)
show("ne declined other", lambda: own != OwnNe())
eq_only = EqOnly()
show("eq declined same", lambda: eq_only == eq_only)
show("eq declined other", lambda: EqOnly() == EqOnly())
show("ne from declined eq", lambda: eq_only != eq_only)
show("str subclass ne", lambda: StrEq('a') != 'b')
show("str ne subclass", lambda: 'b' != StrEq('a'))
show("int subclass eq", lambda: IntEq(1) == 1)
show("int subclass ne", lambda: IntEq(1) != 1)
show("int subclasses eq", lambda: IntEq(1) == IntEq(1))
show("int subclasses ne", lambda: IntEq(1) != IntEq(1))

print("-- __eq__ without __hash__")


class Equal:
    def __eq__(self, other):
        return True


class Hashed:
    def __hash__(self):
        return 7


class EqualChild(Hashed):
    def __eq__(self, other):
        return True


class Restored(Hashed):
    def __eq__(self, other):
        return True

    __hash__ = Hashed.__hash__


class Later:
    pass


Later.__eq__ = lambda self, other: True
Made = type('Made', (), {'__eq__': lambda self, other: True})
show("class hash", lambda: Equal.__hash__)
show("hash", lambda: hash(Equal()))
show("child hash", lambda: hash(EqualChild()))
show("restored hash", lambda: hash(Restored()))
show("later hash", lambda: type(hash(Later())).__name__)
show("made hash", lambda: hash(Made()))
show("in set", lambda: {EqualChild()})
show("as key", lambda: {EqualChild(): 1})
show("str subclass hash", lambda: hash(StrEq('a')))
show("own dict", lambda: '__hash__' in vars(Equal))


class EqualTuple(tuple):
    def __eq__(self, other):
        return True


class SuperHash(Ident):
    def __hash__(self):
        return super().__hash__()


class Mixed(str, Equal):
    pass


class MixedLater(Equal, str):
    pass


show("items hash", lambda: hash(Items()))
show("items key", lambda: {Items(): 1})
show("pairs hash attribute", lambda: Pairs().__hash__)
show("tuple subclass hash", lambda: hash(EqualTuple((1,))))
show("ident hash method", lambda: Ident('a').__hash__() == hash('a'))
show("super hash", lambda: SuperHash('a').__hash__() == hash('a'))
show("str before equal", lambda: {Mixed('a'): 1}['a'])
show("equal before str", lambda: hash(MixedLater('a')))
import collections.abc
show("hashable", lambda: isinstance(Equal(), collections.abc.Hashable))
import datetime
zone = datetime.timezone(datetime.timedelta(hours=1))
moment = datetime.datetime(2020, 1, 2, 3, 4)
show("timezone key", lambda: {zone: 1}[datetime.timezone(datetime.timedelta(hours=1))])
show("datetime key", lambda: {moment: 1}[datetime.datetime(2020, 1, 2, 3, 4)])

print("-- unary operators")


class Positive:
    def __pos__(self):
        return "pos"

    def __neg__(self):
        return "neg"

    def __invert__(self):
        return "inv"


class Plain:
    pass


show("neg number", lambda: -Number(2))
show("pos number", lambda: +Number(2))
show("inv number", lambda: ~Number(2))
show("neg real", lambda: -Real(2.5))
show("pos real", lambda: +Real(2.5))
show("pos bool", lambda: +True)
show("pos", lambda: +Positive())
show("neg", lambda: -Positive())
show("inv", lambda: ~Positive())
show("pos str", lambda: +"s")
show("neg str", lambda: -"s")
show("inv float", lambda: ~1.5)
show("neg ident", lambda: -Ident("s"))
show("pos none", lambda: +None)
show("pos list", lambda: +[1])
show("pos plain", lambda: +Plain())
show("neg plain", lambda: -Plain())
import operator
show("operator pos", lambda: operator.pos(Number(3)))
show("operator neg", lambda: operator.neg(Number(3)))
show("operator pos plain", lambda: operator.pos(Plain()))


print("-- float bitwise, keys views, metaclasses, keyed membership, bound unary methods, %")


class Bits(int):
    def __rand__(self, other):
        return ("rand", other)

    def __rlshift__(self, other):
        return ("rlshift", other)

    def __rxor__(self, other):
        return ("rxor", other)


show("float and", lambda: 2.5 & Bits(2))
show("float xor", lambda: 2.5 ^ Bits(2))
show("float lshift", lambda: 2.5 << Bits(2))
show("int and", lambda: 6 & Bits(2))
show("float and int", lambda: 2.5 & 2)


class Keys(list):
    pass


view = {"x": 1, "y": 2}
show("view and", lambda: sorted(view.keys() & Keys(["x"])))
show("view or", lambda: sorted(view.keys() | Keys(["z"])))
show("view sub", lambda: sorted(view.keys() - Keys(["x"])))
show("view xor", lambda: sorted(view.keys() ^ Keys(["x", "z"])))
show("view on the right and", lambda: sorted(Keys(["x"]) & view.keys()))
show("view on the right sub", lambda: sorted(Keys(["x", "z"]) - view.keys()))
show("view and list", lambda: sorted(view.keys() & ["y"]))


class PopEq(type):
    def __new__(mcls, name, bases, ns):
        print("namespace has __hash__", "__hash__" in ns)
        ns.pop("__eq__", None)
        return super().__new__(mcls, name, bases, ns)


class Popped(metaclass=PopEq):
    def __eq__(self, other):
        return True


class Kept(metaclass=PopEq):
    def __eq__(self, other):
        return True

    __hash__ = None


class Unchanged(type):
    def __new__(mcls, name, bases, ns):
        return super().__new__(mcls, name, bases, ns)


class Watched(metaclass=Unchanged):
    def __eq__(self, other):
        return True


show("metaclass popped __eq__", lambda: type(hash(Popped())).__name__)
show("metaclass popped __hash__", lambda: Popped.__hash__ is None)
show("metaclass kept __hash__", lambda: hash(Kept()))
show("metaclass left __eq__", lambda: hash(Watched()))
show("metaclass left __hash__", lambda: Watched.__hash__)


class EqInt(int):
    def __eq__(self, other):
        return int(self) == other


class HashlessList(list):
    pass


show("eq int in set", lambda: EqInt(1) in {1})
show("eq int in dict", lambda: EqInt(1) in {1: "a"})
show("eq int not in frozenset", lambda: EqInt(1) not in frozenset({1}))
show("eq int in keys", lambda: EqInt(1) in {1: 2}.keys())
show("eq int in list", lambda: EqInt(1) in [1])
show("eq int get", lambda: {1: "a"}.get(EqInt(1)))
show("eq int item", lambda: {1: "a"}[EqInt(1)])
show("eq int set", lambda: {EqInt(1)})
show("list subclass in set", lambda: HashlessList([1]) in {1})
show("list subclass in dict", lambda: HashlessList([1]) in {1: 2})


class StaticPos:
    @staticmethod
    def __pos__():
        return "static pos"


class ClassPos:
    @classmethod
    def __pos__(cls):
        return ("class pos", cls.__name__)


class Bound:
    @staticmethod
    def __neg__():
        return "static neg"

    @classmethod
    def __invert__(cls):
        return ("class invert", cls.__name__)


show("static pos", lambda: +StaticPos())
show("class pos", lambda: +ClassPos())
show("static neg", lambda: -Bound())
show("class invert", lambda: ~Bound())


class RightMod(str):
    def __rmod__(self, other):
        return ("rmod", other)


class DeclinesMod(str):
    def __rmod__(self, other):
        return NotImplemented


class ImodDeclines(str):
    def __imod__(self, other):
        return NotImplemented


class Template(str):
    pass


class RightTemplate(Template):
    def __rmod__(self, other):
        return ("template rmod", str(other))


show("str % subclass", lambda: "%s!" % RightMod("x"))
show("bytes % str subclass", lambda: b"%s!" % RightMod("x"))
show("str % declining subclass", lambda: "%s!" % DeclinesMod("x"))
show("subclass % its subclass", lambda: Template("%s!") % RightTemplate("x"))
show("subclass % other subclass", lambda: Template("%s!") % RightMod("x"))


def imod_declines():
    s = ImodDeclines("%s!")
    s %= "x"
    return s, type(s).__name__


def imod_right():
    s = "%s!"
    s %= RightMod("x")
    return s


show("%= declined", imod_declines)
show("%= subclass on the right", imod_right)


class Tags(set):
    pass


class FrozenEq(frozenset):
    def __eq__(self, other):
        return frozenset(self) == other


show("set subclass in set", lambda: Tags({1}) in {frozenset({1})})
show("set subclass in frozenset", lambda: Tags({1}) in frozenset({frozenset({1})}))
show("set subclass not in set", lambda: Tags({2}) not in {frozenset({1})})
show("set subclass in dict", lambda: Tags({1}) in {frozenset({1}): 2})
show("set subclass in keys", lambda: Tags({1}) in {frozenset({1}): 2}.keys())
show("frozenset subclass with __eq__ in set", lambda: FrozenEq({1}) in {frozenset({1})})


class StaticRight(str):
    @staticmethod
    def __rmod__(left):
        return left + " reflected"


class ClassRight(str):
    @classmethod
    def __rmod__(cls, left):
        return (cls.__name__, left)


class StaticAdd:
    @staticmethod
    def __add__(other):
        return ("static add", other)

    @classmethod
    def __radd__(cls, other):
        return ("class radd", cls.__name__, other)


def static_iadd():
    s = StaticAdd()
    s += 2
    return s


show("static __rmod__", lambda: "%s" % StaticRight("x"))
show("class __rmod__", lambda: "%s" % ClassRight("x"))
show("static __add__", lambda: StaticAdd() + 1)
show("class __radd__", lambda: 1 + StaticAdd())
show("static __add__ for +=", static_iadd)


class Refuses(type):
    def __new__(mcls, name, bases, ns):
        raise RuntimeError("not this metaclass")


class Record:
    __metaclass__ = Refuses

    def __eq__(self, other):
        return True


class Based(Hashed):
    __metaclass__ = Refuses


show("body __metaclass__", lambda: (Record.__hash__ is None, type(Record).__name__))
show("body __metaclass__ with a base", lambda: type(Based).__name__)


class Odd(list):
    def __iter__(self):
        return iter(["y"])


show("view and own iteration", lambda: sorted(view.keys() & Odd(["x"])))
show("own iteration and view", lambda: sorted(Odd(["x"]) & view.keys()))
show("own iteration minus view", lambda: sorted(Odd(["x"]) - view.keys()))
show("view or own iteration", lambda: sorted(view.keys() | Odd(["z"])))


class Parts(list):
    __add__ = list.__add__
    __iter__ = list.__iter__


class Joiner(str):
    glue = str.join


show("list __add__ as a member", lambda: Parts([1]) + [2])
show("list __iter__ as a member with a view", lambda: sorted(view.keys() & Parts(["x"])))
show("list __add__ read from an object", lambda: Parts([1]).__add__([3]))
show("list __add__ read from the type", lambda: list.__add__([1], [4]))
show("str join as a member", lambda: Joiner(",").glue(["a", "b"]))
show("str join read from the type", lambda: str.join("-", ["a", "b"]))


class ForeignIter:
    __iter__ = list.__iter__


class Wiped(dict):
    clear = list.clear


class AliasedNumber(int):
    __add__ = int.__add__

    def __radd__(self, other):
        return 99


class OwnIter(list):
    __iter__ = list.__iter__


show("foreign __iter__", lambda: iter(ForeignIter()))
show("foreign clear", lambda: Wiped(a=1).clear())
show("number + number", lambda: AliasedNumber(1) + AliasedNumber(2))
show("int + number", lambda: 1 + AliasedNumber(2))
show("own __iter__", lambda: list(OwnIter([1, 2])))
show("int __add__ float", lambda: int.__add__(1, 2.5))
show("int __eq__ float", lambda: int.__eq__(1, 1.0))
show("float __eq__ int", lambda: float.__eq__(1.0, 1))
show("list __eq__ int", lambda: [1].__eq__(5))
show("str __mod__", lambda: '%s!'.__mod__('x'))
show("str __rmod__", lambda: 'x'.__rmod__('%s!'))
show("list __contains__", lambda: [1, 2].__contains__(2))
show("list __add__ int", lambda: [1].__add__(5))
show("int __add__ number", lambda: int.__add__(1, AliasedNumber(2)))
show("list.__iter__ of int", lambda: list.__iter__(5))
show("str.lower of int", lambda: str.lower(5))
show("dict.get of list", lambda: dict.get([], 1))


print("-- what the types have from object")


class Shown(int):
    def __repr__(self):
        return "Shown!"


class Pair(tuple):
    def __init__(self, items):
        tuple.__init__(self)
        self.n = len(items)


show("tuple __init__ of object", lambda: tuple.__init__(object()))
show("int __init__ with more", lambda: int.__init__(5, 1, 2))
show("list __str__ of int", lambda: list.__str__(42))
show("dict __str__ of list", lambda: dict.__str__([1]))
show("int __str__ of str", lambda: int.__str__("x"))
show("int __str__ of a subclass", lambda: int.__str__(Shown(1)))
show("int __str__ is object's", lambda: int.__str__ is object.__str__)
show("tuple __init__ is object's", lambda: tuple.__init__ is object.__init__)
show("str __str__ is object's", lambda: str.__str__ is object.__str__)
show("list __init__ is object's", lambda: list.__init__ is object.__init__)
show("str __str__ of int", lambda: str.__str__(5))
show("tuple subclass init", lambda: Pair((1, 2)).n)

print("-- bytes take buffers after them")

import array

released = memoryview(b"x")
released.release()


class Blob(bytes):
    pass


show("bytes __add__ bytearray", lambda: b"a".__add__(bytearray(b"b")))
show("bytes __add__ view", lambda: b"a".__add__(memoryview(b"b")))
show("bytes __add__ array", lambda: b"a".__add__(array.array("b", [1, 2])))
show("bytes __add__ through the type", lambda: bytes.__add__(Blob(b"x"), memoryview(b"y")))
show("subclass __add__ bytearray", lambda: Blob(b"x").__add__(bytearray(b"y")))
show("bytes __add__ str", lambda: b"a".__add__("x"))
show("bytes __add__ stepping view", lambda: b"a".__add__(memoryview(b"abcd")[::2]))
show("bytes + stepping view", lambda: b"a" + memoryview(b"abcd")[::2])
show("bytes __add__ released view", lambda: b"a".__add__(released))
show("bytes + released view", lambda: b"a" + released)

print("-- a reflected % formats the receiver itself")


class Label(str):
    def __str__(self):
        return "display"

    def __repr__(self):
        return "Label(shown)"


class RawBlob(bytes):
    def __repr__(self):
        return "RawBlob(shown)"


class SuperMod(str):
    def __str__(self):
        return "through super"

    def __rmod__(self, other):
        return super().__rmod__(other)


show("str __rmod__ %s", lambda: str.__rmod__(Label("raw"), "%s"))
show("str __rmod__ %r", lambda: str.__rmod__(Label("raw"), "%r"))
show("subclass __rmod__ %s", lambda: Label("raw").__rmod__("%s"))
show("str __mod__ subclass", lambda: str.__mod__("%s", Label("raw")))
show("subclass __mod__", lambda: Label("<%s>").__mod__("v"))
show("bytes __rmod__ %r", lambda: bytes.__rmod__(RawBlob(b"v"), b"%r"))
show("bytes __rmod__ %b", lambda: bytes.__rmod__(RawBlob(b"v"), b"%b"))
show("bytes __rmod__ %s", lambda: bytes.__rmod__(RawBlob(b"v"), b"%s"))
show("subclass bytes __rmod__ %a", lambda: RawBlob(b"v").__rmod__(b"[%a]"))
show("super __rmod__", lambda: "%s" % SuperMod("raw"))
show("int subclass __add__ float", lambda: Shown(2).__add__(2.5))
show("int subclass __radd__", lambda: Shown(2).__radd__(3))

print("-- what % takes as a mapping, and bytes as themselves")


class IndexedText(str):
    def __getitem__(self, key):
        return "item"


class OwnBytes(bytes):
    def __bytes__(self):
        return b"override"


class Row(tuple):
    pass


class Column(list):
    pass


class Keyed(dict):
    pass


show("literal % str with __getitem__", lambda: "literal" % IndexedText("unused"))
show("str with __getitem__ __rmod__", lambda: IndexedText("unused").__rmod__("literal"))
show("%s % str with __getitem__", lambda: "<%s>" % IndexedText("x"))
show("literal % list", lambda: "literal" % [1])
show("literal % list subclass", lambda: "literal" % Column([1]))
show("literal % bytes", lambda: "literal" % b"x")
show("literal % int", lambda: "literal" % 5)
show("key % list", lambda: "%(a)s" % [1])
show("key % bytes", lambda: "%(a)s" % b"x")
show("key % dict subclass", lambda: "%(a)s" % Keyed(a=1))
show("two % tuple subclass", lambda: "%s %s" % Row((1, 2)))
show("literal % empty tuple subclass", lambda: "literal" % Row(()))
show("bytes literal % bytes subclass", lambda: b"literal" % OwnBytes(b"x"))
show("bytes literal % bytearray", lambda: b"literal" % bytearray(b"x"))
show("bytes literal % list", lambda: b"literal" % [1])
show("bytes literal % view", lambda: b"literal" % memoryview(b"x"))
show("bytes key % dict subclass", lambda: b"%(a)s" % Keyed({b"a": b"v"}))
show("%b of bytes with __bytes__", lambda: b"%b" % OwnBytes(b"raw"))
show("%s of bytes with __bytes__", lambda: b"%s" % OwnBytes(b"raw"))
show("bytes __rmod__ %b with __bytes__", lambda: bytes.__rmod__(OwnBytes(b"raw"), b"%b"))
show("subclass __rmod__ %s with __bytes__", lambda: OwnBytes(b"raw").__rmod__(b"%s"))
show("%r of bytes with __bytes__", lambda: b"%r" % OwnBytes(b"raw"))


class Count(int):
    def __getitem__(self, key):
        return "widgets"


show("key % int subclass with __getitem__", lambda: "%(label)s" % Count(3))
show("literal % int subclass with __getitem__", lambda: "literal" % Count(3))
show("%s % int subclass with __getitem__", lambda: "%s" % Count(3))
show("key % int subclass", lambda: "%(x)s" % Shown(3))
show("key % int", lambda: "%(a)s" % 5)
show("key % tuple", lambda: "%(a)s" % (1,))
show("key % str", lambda: "%(a)s" % "x")
show("bytes key % bytearray", lambda: b"%(name)b" % bytearray(b"raw"))
show("bytes key % bytes", lambda: b"%(name)b" % b"raw")
show("bytes key % int", lambda: b"%(a)s" % 5)
show("open key % int", lambda: "%(a" % 5)
show("open key % dict", lambda: "%(a" % {})
show("key with parentheses", lambda: "%((a))s" % {"(a)": 1})
show("key with inner parentheses", lambda: "%(a(b)c)s" % {"a(b)c": 2})
show("key with an open parenthesis", lambda: "%((a)s" % {})
show("bytes key with parentheses", lambda: b"%((a))s" % {b"(a)": b"v"})

import enum


class Hue(enum.Enum):
    RED = 1


class Indexing(type):
    def __getitem__(cls, key):
        return "meta:" + key


class IndexedClass(metaclass=Indexing):
    pass


class ItemsOnly:
    def __getitem__(self, key):
        return "v"


show("open key % enum class", lambda: "%(RED" % Hue)
show("key % enum class", lambda: "%(RED)s" % Hue)
show("literal % enum class", lambda: "literal" % Hue)
show("bytes key % enum class", lambda: b"%(RED)s" % Hue)
show("key % class with a subscripting metaclass", lambda: "%(a)s" % IndexedClass)
show("literal % class with a subscripting metaclass", lambda: "literal" % IndexedClass)
show("key % class with __getitem__", lambda: "%(a)s" % ItemsOnly)
show("literal % class with __getitem__", lambda: "literal" % ItemsOnly)
show("literal % list type", lambda: "literal" % list)
show("key % enum member", lambda: "%(a)s" % Hue.RED)


class BothHooks(metaclass=Indexing):
    def __class_getitem__(cls, key):
        return "generic:" + key


class ClassIndexing(type):
    @classmethod
    def __getitem__(meta, key):
        return meta.__name__ + ":" + key


class ByClassMethod(metaclass=ClassIndexing):
    pass


class StaticIndexing(type):
    @staticmethod
    def __getitem__(key):
        return "static:" + key


class ByStatic(metaclass=StaticIndexing):
    pass


class GenericOnly:
    def __getitem__(self, key):
        return "instance"

    def __class_getitem__(cls, key):
        return "generic:" + key


show("key % class with both hooks", lambda: "%(a)s" % BothHooks)
show("class with both hooks indexed", lambda: BothHooks["a"])
show("key % class method metaclass", lambda: "%(a)s" % ByClassMethod)
show("class method metaclass indexed", lambda: ByClassMethod["a"])
show("key % static method metaclass", lambda: "%(a)s" % ByStatic)
show("static method metaclass indexed", lambda: ByStatic["a"])
show("generic class indexed", lambda: GenericOnly["a"])
show("generic object indexed", lambda: GenericOnly()["a"])
show("enum class indexed", lambda: Hue["RED"])

print("-- each conversion in CPython's order")

import collections

show("missing key, no conversion", lambda: "%(MISSING)" % Hue)
show("missing key in a dict, no conversion", lambda: "%(MISSING)" % {})
show("key, no conversion", lambda: "%(a)" % {"a": 1})
show("missing key, unknown conversion", lambda: "%(b)z" % {"a": 1})
show("key, unknown conversion", lambda: "%(a)z" % {"a": 1})
show("key, percent", lambda: "%(a)%" % {"a": 1})
show("missing key, percent", lambda: "%(b)%" % {"a": 1})
show("missing key, width", lambda: "%(b)5" % {"a": 1})
show("bytes missing key", lambda: b"%(b)" % {b"a": 1})
show("key with a star width", lambda: "%(a)*d" % {"a": 5})
show("star width of a dict", lambda: "%*d" % {"a": 1})
show("second missing key", lambda: "%(a)s %(b)s" % {"a": 1})
show("key % defaultdict", lambda: "%(a)s" % collections.defaultdict(int))
show("bytes key % str keys", lambda: b"%(a)s" % {"a": 1})
show("width then percent", lambda: "%5%" % ())
show("width then percent with a value", lambda: "%5%" % 1)
show("bytes width then percent", lambda: b"%5%" % 1)
show("unknown conversion, no value", lambda: "%z" % ())
show("unknown conversion", lambda: "ab%z" % 1)
show("bytes unknown conversion", lambda: b"%z" % 1)
show("b in text", lambda: "%b" % b"x")
show("lengths", lambda: "%ld %hd %Lf" % (5, 6, 1.5))
show("flag after width", lambda: "%5-d" % 5)
show("left and zero", lambda: "%-05d" % 5)
show("negative star width", lambda: "%*d" % (-5, 1))
show("negative star precision", lambda: "%.*f" % (-2, 1.5))
show("two stars, one value", lambda: "%*.*d" % (5,))
show("star of str", lambda: "%*d" % ("x", 1))
show("star of bool", lambda: "%*d" % (True, 1))
show("unprintable conversion", lambda: "é%\x01" % 1)
show("non-ASCII conversion", lambda: "%é" % 1)
show("bytes non-ASCII conversion", lambda: b"%\xe9" % 1)
show("lone percent", lambda: "%" % ())
show("trailing percent after a key", lambda: "%(a)s%" % {"a": 1})
show("dot, no conversion", lambda: "%." % 1)
show("dot, no precision", lambda: "%.d" % 1)


class PropertyIndexing(type):
    @property
    def __getitem__(cls):
        return lambda key: key.upper()


class PropertyBoth(metaclass=PropertyIndexing):
    def __class_getitem__(cls, key):
        return "fallback"


show("property metaclass indexed", lambda: PropertyBoth["id"])
show("key % property metaclass", lambda: "%(id)s" % PropertyBoth)
show("two lengths", lambda: "%lld" % 5)
show("bytes two lengths", lambda: b"%lld" % 5)
show("length then s", lambda: "%ls" % "x")


def missing_key_argument(template):
    try:
        template % {}
    except KeyError as e:
        return e.args[0]


show("bytes missing key argument", lambda: missing_key_argument(b"%(k)s"))
show("text missing key argument", lambda: missing_key_argument("%(k)s"))


class OwnerGetter:
    def __get__(self, instance, owner):
        def lookup(key):
            return (instance.__name__, owner.__name__, key)

        return lookup


class OwnerLabel:
    def __get__(self, instance, owner):
        return (instance.__name__, owner.__name__)


class DescriptorIndexing(type):
    __getitem__ = OwnerGetter()
    label = OwnerLabel()


class DescriptorIndexed(metaclass=DescriptorIndexing):
    pass


class DescriptorChild(DescriptorIndexed):
    pass


show("descriptor metaclass indexed", lambda: DescriptorIndexed[3])
show("descriptor metaclass indexed subclass", lambda: DescriptorChild["k"])
show("descriptor metaclass member", lambda: DescriptorChild.label)
show("key % descriptor metaclass", lambda: "%(a)s" % DescriptorIndexed)


class DerivedIndexing(DescriptorIndexing):
    pass


class DerivedIndexed(metaclass=DerivedIndexing):
    pass


show("descriptor of a base metaclass indexed", lambda: DerivedIndexed[4])
show("descriptor of a base metaclass member", lambda: DerivedIndexed.label)

getters_run = []


class ClassMethodGetter:
    @classmethod
    def __get__(cls, instance, owner):
        getters_run.append("class method")
        return lambda key: key


class StaticGetter:
    @staticmethod
    def __get__(descriptor, instance, owner):
        getters_run.append("static method")
        return lambda key: ("static", key)


class ClassMethodIndexing(type):
    __getitem__ = ClassMethodGetter()


class StaticIndexing2(type):
    __getitem__ = StaticGetter()


class ByClassMethodGetter(metaclass=ClassMethodIndexing):
    pass


class ByStaticGetter(metaclass=StaticIndexing2):
    pass


class HoldsGetters:
    by_class_method = ClassMethodGetter()
    by_static = StaticGetter()


show("class method __get__ indexed", lambda: ByClassMethodGetter[3])
show("key % class method __get__", lambda: "%(a)s" % ByClassMethodGetter)
show("class method __get__ on an object", lambda: HoldsGetters().by_class_method)
show("class method __get__ on a class", lambda: HoldsGetters.by_class_method)
show("static method __get__ indexed", lambda: ByStaticGetter[3])
show("static method __get__ on an object", lambda: HoldsGetters().by_static(1))
show("getters that ran", lambda: getters_run)
show("decorated types", lambda: (type(classmethod(len)).__name__, type(staticmethod(len)).__name__))
show("decorated type is the type", lambda: type(classmethod(len)) is classmethod)


def decorator_type_checks(make):
    made = make(len)
    return (
        type(made) is make,
        made.__class__ is make,
        type(type(made)) is type,
        isinstance(type(made), type),
        isinstance(make, type),
        isinstance(made, make),
        repr(make),
    )


show("staticmethod as a type", lambda: decorator_type_checks(staticmethod))
show("classmethod as a type", lambda: decorator_type_checks(classmethod))


class AnnotatedBase:
    x: int


class AnnotatedChild(AnnotatedBase):
    pass


def annotations_of(*kinds):
    import inspect

    return [sorted(inspect.get_annotations(kind)) for kind in kinds]


show("annotations of built-in types", lambda: annotations_of(staticmethod, classmethod, int))
show("annotations not inherited", lambda: annotations_of(AnnotatedBase, AnnotatedChild))
