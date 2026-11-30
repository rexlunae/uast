# What answers an operator once the operands' own methods have declined:
# the operator of a built-in type an operand is, or extends when its class
# says nothing itself of that side, as CPython's type slots do. A class
# that declines `__add__` has given up its base's `+`; an int's operators
# take no float, and a float's take an int; a sequence concatenates from
# the left only. Also `!=` asking `__eq__` only of a side with no `__ne__`,
# a class defining `__eq__` without `__hash__` having no hash, and unary
# operators of int and float subclasses and through `__pos__`.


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
