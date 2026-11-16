# Which operand of an operator between two objects is asked, and in which
# order: a class deriving from the other operand's goes first when it says
# its side anew (for a comparison, whenever it derives from it), and two
# objects of one class are asked from the left only (but both ways for a
# comparison). Each case prints the calls made as well as the result.
calls = []


def tally(name, f):
    del calls[:]
    try:
        print(name, repr(f()), calls)
    except Exception as e:
        print(name, type(e).__name__, e, calls)


def kind_only(name, f):
    del calls[:]
    try:
        print(name, repr(f()), calls)
    except Exception as e:
        print(name, type(e).__name__, calls)


class Base:
    def __add__(self, other):
        calls.append('base add')
        return NotImplemented

    def __radd__(self, other):
        calls.append('base radd')
        return NotImplemented

    def __sub__(self, other):
        calls.append('base sub')
        return 'base sub'

    def __rsub__(self, other):
        calls.append('base rsub')
        return 'base rsub'


class Anew(Base):
    def __radd__(self, other):
        calls.append('anew radd')
        return NotImplemented

    def __rsub__(self, other):
        calls.append('anew rsub')
        return 'anew rsub'


class Kept(Base):
    pass


class Deeper(Anew):
    pass


class DeeperAnew(Anew):
    def __radd__(self, other):
        calls.append('deeper anew radd')
        return 'deeper anew radd'


class Right:
    def __radd__(self, other):
        calls.append('right radd')
        return 'right radd'

    def __rmul__(self, other):
        calls.append('right rmul')
        return NotImplemented


class Bare:
    pass


class BareRight(Bare):
    def __radd__(self, other):
        calls.append('bare right radd')
        return 'bare right radd'


class Left:
    def __add__(self, other):
        calls.append('left add')
        return 'left add'


class LeftRight(Left):
    def __radd__(self, other):
        calls.append('left right radd')
        return 'left right radd'


class LeftShy(Left):
    def __radd__(self, other):
        calls.append('left shy radd')
        return NotImplemented


class Forward(Base):
    def __add__(self, other):
        calls.append('forward add')
        return 'forward add'


class Closed(Base):
    __radd__ = None


class ClosedLeft(Base):
    __add__ = None


class Whole(int):
    pass


class WholeAnew(Whole):
    def __radd__(self, other):
        calls.append('whole anew radd')
        return 'whole anew radd'

    def __rmul__(self, other):
        calls.append('whole anew rmul')
        return NotImplemented


class WholeRight(int):
    def __radd__(self, other):
        calls.append('whole right radd')
        return 'whole right radd'


class Text(str):
    def __radd__(self, other):
        calls.append('text radd')
        return 'text radd'


class TextDeep(Text):
    def __radd__(self, other):
        calls.append('text deep radd')
        return NotImplemented


class Items(list):
    def __radd__(self, other):
        calls.append('items radd')
        return 'items radd'


class ItemsDeep(Items):
    def __radd__(self, other):
        calls.append('items deep radd')
        return 'items deep radd'


def aug(a, b):
    a += b
    return a


def aug_sub(a, b):
    a -= b
    return a


tally('same', lambda: Base() + Base())
tally('same sub', lambda: Base() - Base())
tally('anew after', lambda: Base() + Anew())
tally('anew after sub', lambda: Base() - Anew())
tally('anew before', lambda: Anew() + Base())
tally('anew before sub', lambda: Anew() - Base())
tally('anew same', lambda: Anew() + Anew())
tally('kept after', lambda: Base() + Kept())
tally('kept before', lambda: Kept() + Base())
tally('kept sub', lambda: Base() - Kept())
tally('deeper after', lambda: Base() + Deeper())
tally('deeper after anew', lambda: Anew() + Deeper())
tally('deeper anew after', lambda: Anew() + DeeperAnew())
tally('deeper anew after base', lambda: Base() + DeeperAnew())
tally('deeper siblings', lambda: Deeper() + DeeperAnew())
tally('siblings', lambda: Kept() + Anew())
tally('right', lambda: Base() + Right())
tally('right same', lambda: Right() + Right())
tally('right times', lambda: Right() * Right())
tally('right first', lambda: Right() + Base())
tally('bare', lambda: Bare() + BareRight())
tally('bare same', lambda: BareRight() + BareRight())
tally('bare before', lambda: BareRight() + Bare())
tally('left', lambda: Left() + LeftRight())
tally('left shy', lambda: Left() + LeftShy())
tally('left same', lambda: LeftRight() + LeftRight())
tally('forward', lambda: Base() + Forward())
tally('forward before', lambda: Forward() + Base())
tally('closed', lambda: Base() + Closed())
tally('closed before', lambda: Closed() + Base())
tally('closed same', lambda: Closed() + Closed())
tally('closed left', lambda: ClosedLeft() + Base())
tally('closed left after', lambda: Base() + ClosedLeft())
tally('whole', lambda: Whole(1) + WholeAnew(2))
tally('whole same', lambda: WholeAnew(1) + WholeAnew(2))
tally('whole plain', lambda: 1 + WholeAnew(2))
tally('whole before', lambda: WholeAnew(1) + Whole(2))
tally('whole times', lambda: Whole(3) * WholeAnew(2))
tally('whole times plain', lambda: 3 * WholeAnew(2))
tally('whole right same', lambda: WholeRight(1) + WholeRight(2))
tally('whole right plain', lambda: 1 + WholeRight(2))
tally('text same', lambda: Text('a') + Text('b'))
tally('text plain', lambda: 'a' + Text('b'))
tally('text deep', lambda: Text('a') + TextDeep('b'))
tally('items same', lambda: Items([1]) + Items([2]))
tally('items plain', lambda: [1] + Items([2]))
tally('items deep', lambda: Items([1]) + ItemsDeep([2]))
kind_only('aug same', lambda: aug(Base(), Base()))
kind_only('aug anew', lambda: aug(Base(), Anew()))
tally('aug sub anew', lambda: aug_sub(Base(), Anew()))
tally('aug bare', lambda: aug(Bare(), BareRight()))
kind_only('aug bare same', lambda: aug(BareRight(), BareRight()))
tally('aug left', lambda: aug(Left(), LeftRight()))
tally('aug whole', lambda: aug(Whole(1), WholeAnew(2)))
tally('aug items', lambda: aug(Items([1]), ItemsDeep([2])))


class Ordered:
    def __init__(self, name):
        self.name = name

    def __eq__(self, other):
        calls.append('%s eq' % self.name)
        return NotImplemented

    def __lt__(self, other):
        calls.append('%s lt' % self.name)
        return NotImplemented

    def __gt__(self, other):
        calls.append('%s gt' % self.name)
        return NotImplemented

    def __le__(self, other):
        calls.append('%s le' % self.name)
        return NotImplemented

    def __ge__(self, other):
        calls.append('%s ge' % self.name)
        return NotImplemented

    __hash__ = None


class OrderedKept(Ordered):
    pass


class OrderedAnew(Ordered):
    def __eq__(self, other):
        calls.append('%s anew eq' % self.name)
        return NotImplemented

    def __gt__(self, other):
        calls.append('%s anew gt' % self.name)
        return True

    __hash__ = None


class Unrelated:
    def __eq__(self, other):
        calls.append('unrelated eq')
        return NotImplemented

    def __gt__(self, other):
        calls.append('unrelated gt')
        return NotImplemented

    __hash__ = None


class Plain:
    pass


class PlainEq(Plain):
    def __eq__(self, other):
        calls.append('plain eq')
        return True

    __hash__ = None


tally('eq same', lambda: Ordered('a') == Ordered('b'))
tally('eq kept', lambda: Ordered('a') == OrderedKept('b'))
tally('eq kept before', lambda: OrderedKept('a') == Ordered('b'))
tally('eq anew', lambda: Ordered('a') == OrderedAnew('b'))
tally('eq anew before', lambda: OrderedAnew('a') == Ordered('b'))
tally('eq unrelated', lambda: Ordered('a') == Unrelated())
tally('eq siblings', lambda: OrderedKept('a') == OrderedAnew('b'))
tally('lt same', lambda: Ordered('a') < Ordered('b'))
tally('lt kept', lambda: Ordered('a') < OrderedKept('b'))
tally('lt kept before', lambda: OrderedKept('a') < Ordered('b'))
tally('lt anew', lambda: Ordered('a') < OrderedAnew('b'))
tally('lt anew before', lambda: OrderedAnew('a') < Ordered('b'))
tally('gt anew', lambda: Ordered('a') > OrderedAnew('b'))
tally('lt unrelated', lambda: Ordered('a') < Unrelated())
tally('le kept', lambda: Ordered('a') <= OrderedKept('b'))
tally('ge anew', lambda: Ordered('a') >= OrderedAnew('b'))
tally('ne kept', lambda: Ordered('a') != OrderedKept('b'))
tally('ne anew', lambda: Ordered('a') != OrderedAnew('b'))
tally('ne same', lambda: Ordered('a') != Ordered('b'))
tally('plain eq', lambda: (Plain() == PlainEq(), PlainEq() == Plain(), Plain() != PlainEq(), PlainEq() != Plain()))
tally('plain same', lambda: (Plain() == Plain(), Plain() != Plain()))
tally('in list', lambda: (Ordered('a') in [OrderedKept('b')], Ordered('a') in [OrderedAnew('b')]))
