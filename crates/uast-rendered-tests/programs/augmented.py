# Augmented assignment and the order assignments evaluate their parts in.
a = [1, 2]
b = a
a += [3]
print(a, b, a is b)

def grow(out):
    out += ["x"]
grown = []
grow(grown)
print(grown)

a += (4, 5)          # any iterable extends a list in place
a += "ab"
print(b)
a *= 2
print(len(b))

s = {1}
t = s
s |= {2}
s &= {1, 2, 3}
s -= {1}
s ^= {7}
print(sorted(t), s is t)

d = {"a": 1}
e = d
d |= {"b": 2}
print(e, d is e)

ba = bytearray(b"ab")
bb = ba
ba += b"cd"
print(bb, ba is bb)

tup = (1,)
tup2 = tup
tup += (2,)
print(tup, tup2)

text = "a"
text += "b"
n = 5
n += 2; n -= 1; n *= 3; n //= 2; n **= 2; n %= 50; n <<= 2; n >>= 1; n |= 8; n &= 0xff; n ^= 3
print(text, n)
x = 7.0
x /= 2
print(x)

class Tally:
    def __init__(self):
        self.seen = []
    def __iadd__(self, other):
        self.seen.append(other)
        return self
class Plain:
    def __init__(self, v):
        self.v = v
    def __add__(self, other):
        return Plain(self.v + other)
class Declines:
    def __iadd__(self, other):
        return NotImplemented
    def __add__(self, other):
        return "added"
t1 = Tally()
t2 = t1
t1 += 1
t1 += 2
print(t2.seen, t1 is t2)
p = Plain(1)
q = p
p += 4
print(p.v, q.v, p is q)
z = Declines()
z += 1
print(z)

# The target is evaluated once.
calls = []
def index():
    calls.append("index")
    return 0
def holder():
    calls.append("holder")
    return box
box = [[10], 20]
holder()[index()] += [11]
print(box, calls)
class Obj:
    pass
o = Obj()
o.items = []
def obj():
    calls.append("obj")
    return o
obj().items += [1]
obj().count = 1
obj().count += 1
print(o.items, o.count, calls)
m = {"k": [1]}
m["k"] += [2]
m["n"] = 1
m["n"] += 1
print(m)

# A tuple holding a list: the list grows, then the store fails.
pair = ([1],)
try:
    pair[0] += [2]
except TypeError as error:
    print("TypeError", pair)

# Globals and nonlocals.
total = 0
items = []
def bump():
    global total
    total += 1
    items.extend([total])
def outer():
    acc = []
    count = 0
    def inner():
        nonlocal count, acc
        count += 1
        acc += [count]
    inner(); inner()
    return acc, count
bump(); bump()
print(total, items, outer())
import collections
dq = collections.deque([1])
dq2 = dq
dq += [2, 3]
print(list(dq2), dq is dq2)
dq *= 2
print(list(dq2), collections.deque([1, 2], 3) * 2, dq + collections.deque("x"))
bounded = collections.deque([1, 2], maxlen=3)
bounded += [3, 4]
print(bounded)

c = collections.Counter("aab")
c2 = c
c += collections.Counter("abz")
print(sorted(c2.items()), c is c2)
c -= collections.Counter("aaaz")
print(sorted(c.items()))
c |= collections.Counter(b=5, q=1)
c &= collections.Counter(b=3, q=9)
print(sorted(c2.items()), c is c2)
print(sorted((collections.Counter("aab") + collections.Counter("b")).items()),
      sorted((collections.Counter("aab") - collections.Counter("b")).items()),
      sorted((collections.Counter("aab") | collections.Counter("bbb")).items()),
      sorted((collections.Counter("aab") & collections.Counter("bba")).items()))
c.subtract("bb")
print(sorted(c.items()))

# Classes deriving from the built-in containers keep being themselves.
class Names(list):
    pass
names = Names(["a"])
same = names
names += ("b",)
names *= 2
print(names, type(names).__name__, names is same)
class Tags(set):
    pass
tags = Tags({"a"})
same = tags
tags |= {"b"}
tags -= Tags({"a"})
print(sorted(tags), type(tags).__name__, tags is same)
class Table(dict):
    pass
table = Table(a=1)
same = table
table |= [("b", 2)]
print(table, type(table).__name__, table is same)
od = collections.OrderedDict(a=1)
same = od
od |= {"b": 2}
print(list(od.items()), od is same)
dd = collections.defaultdict(list)
dd["k"] += [1]
dd["k"] += [2]
print(dict(dd))

# What an operator's other side answers comes before a list's own growth.
class Wraps:
    def __radd__(self, other):
        return ("wrapped", other)
    def __rmul__(self, other):
        return ("times", other)
    def __ror__(self, other):
        return ("or", sorted(other))
grows = [1]
grows += Wraps()
print(grows)
grows = [1]
grows *= Wraps()
print(grows)
keys = {1}
keys |= Wraps()
print(keys)

# What the operators refuse.
def refused(change):
    try:
        change()
    except TypeError:
        return "TypeError"
    return "allowed"
def set_and_list():
    s = {1}
    s |= [2]
def list_and_int():
    l = [1]
    l += 5
def list_times_float():
    l = [1]
    l *= 1.5
def tuple_and_list():
    t = (1,)
    t += [2]
def int_and_str():
    x = 1
    x += "s"
def dict_and_int():
    d = {}
    d |= 5
def none_and_int():
    n = None
    n += 1
print([refused(change) for change in (set_and_list, list_and_int, list_times_float, tuple_and_list, int_and_str, dict_and_int, none_and_int)])
frozen = frozenset({1})
other = frozen
frozen |= {2}
print(sorted(frozen), sorted(other), frozen is other)

# Slices and strings.
seq = [0, 1, 2, 3, 4]
alias = seq
seq[1:3] += [9]
seq[::2] *= 1
print(alias)
fmt = "%s-%d"
fmt %= ("a", 2)
print(fmt)
ratio = 7
ratio %= 4
print(ratio)
class Field:
    def __init__(self):
        self.__hidden = [0]
    def bump(self):
        self.__hidden += [1]
        self.__hidden[0] += 5
        return self.__hidden
print(Field().bump())
matrix = {(0, 1): 1}
matrix[0, 1] += 1
print(matrix)

# The order an assignment evaluates its parts in.
calls.clear()
def note(what, value):
    calls.append(what)
    return value
class Box:
    pass
box = Box()
items = [0, 1, 2, 3]
table = {}

note("target", box).field = note("value", 1)
print(calls); calls.clear()
note("target", items)[note("key", 0)] = note("value", 5)
print(calls); calls.clear()
note("target", items)[note("start", 1):note("stop", 2)] = note("value", [7, 8])
print(calls, items); calls.clear()
items[note("key", 0)] = note("value", 6)
print(calls); calls.clear()
box.inner = Box()
box.inner.items = [0]
box.inner.items[note("key", 0)] = note("value", 9)
print(calls, box.inner.items); calls.clear()
first = second = note("target", table)[note("key", "k")] = note("value", 3)
print(calls, first, second, table); calls.clear()
note("a", box).x, note("b", items)[note("i", 0)] = note("value", (1, 2))
print(calls, box.x, items[0]); calls.clear()
for note("target", table)[note("key", "loop")] in note("iterable", [1, 2]):
    pass
print(calls, table); calls.clear()
note("target", items)[note("key", 0)] += note("value", 1)
print(calls, items[0]); calls.clear()
note("target", box).field += note("value", 1)
print(calls, box.field); calls.clear()
note("target", items)[note("start", 0):note("stop", 1)] += note("value", [4])
print(calls, items); calls.clear()
total = 0
total += note("value", 1)
print(calls, total); calls.clear()
with open(__file__) as note("target", box).handle:
    pass
print(calls); calls.clear()
del note("target", items)[note("key", 0)]
print(calls, items); calls.clear()

# A name bound again by the value is read before the value is.
i = 0
def moves():
    global i, items
    i = 1
    items = ["new"]
    return 10
old = items
items[i] += moves()
print(old, items)

# A class body's assignments leave only their names in the class.
class Body:
    table = {"k": 1}
    table["k"] += 1
    first, second = 1, 2
    table["n"] = first
print(sorted(name for name in vars(Body) if not name.startswith("__")), Body.table)

# A value named in an assignment is read before a target that binds the name.
class Slot:
    pass
source = 1
slot = Slot()
def rebinding(target):
    global source
    source = 2
    return target
rebinding(slot).n = source
print(slot.n, source)
source = [1]
row = [0, 0, 0]
rebinding(row)[0:1] = source
print(row, source)
source = 1
row[rebinding(1)] = source
print(row)

# A class deriving from a list, a dict or a set changes its objects as they
# do, whatever it makes of `+` and `|`; `*` it is asked about.
class Listed(list):
    def __add__(self, other):
        return "added"
    def __mul__(self, other):
        return "multiplied"
class Mapped(dict):
    def __or__(self, other):
        return "or"
class Kept(set):
    def __or__(self, other):
        return "or"
    def __sub__(self, other):
        return "sub"
class Bare(list):
    pass
class Reflected:
    def __radd__(self, other):
        return "radd"
    def __rmul__(self, other):
        return "rmul"
    def __ror__(self, other):
        return "ror"
    def __rsub__(self, other):
        return "rsub"
    def __iter__(self):
        return iter([9])
listed = same = Listed([1]); listed += [2]
print(listed, listed is same, same)
listed = same = Listed([1]); listed *= 2
print(listed, listed is same, same)
mapped = same = Mapped(a=1); mapped |= {"b": 2}
print(mapped, mapped is same)
kept = same = Kept([1]); kept |= {2}
print(sorted(kept), kept is same)
kept = same = Kept([1, 2]); kept -= {2}
print(sorted(kept), kept is same)
bare = same = Bare([1]); bare += Reflected()
print(bare, bare is same)
bare = same = Bare([1]); bare *= 2
print(bare, bare is same)
# The other side's class is asked before a list is added to as a sequence,
# and by a set that is not given a set; a dict takes what it is given.
row = [1]; row += Reflected(); print(row)
row = [1]; row *= Reflected(); print(row)
some = {1}; some |= Reflected(); print(some)
some = {1}; some -= Reflected(); print(some)
try:
    table = {}; table |= Reflected()
except TypeError:
    print("TypeError")

# What a program gives a class under a name of no variable stays its member.
Made = type("Made", (), {"$flag": 1, "x": 2})
setattr(Made, "$other", 3)
print(sorted(name for name in vars(Made) if not name.startswith("__")), getattr(Made, "$flag"))
print(sorted(name for name in Made.__dict__ if not name.startswith("__")))
class Seen(type):
    def __new__(mcs, name, bases, names):
        print(name, sorted(n for n in names if not n.startswith("__")))
        return super().__new__(mcs, name, bases, names)
class Watched(metaclass=Seen):
    first, second = 1, 2
    table = {}
    table["k"] = first
    total = 0
    total += second

# A class that has the member and declines is not changed where it is.
class Declined(list):
    def __iadd__(self, other):
        return NotImplemented
class DeclinedTable(dict):
    def __ior__(self, other):
        return NotImplemented
class DeclinedSet(set):
    def __ior__(self, other):
        return NotImplemented
class Otherwise:
    def __iadd__(self, other):
        return NotImplemented
    def __add__(self, other):
        return "added"
declined = same = Declined([1]); declined += [2]
print(type(declined).__name__, declined, same)
declined = same = DeclinedTable(a=1); declined |= {"b": 2}
print(type(declined).__name__, declined, same)
declined = same = DeclinedSet([1]); declined |= {2}
print(type(declined).__name__, sorted(declined), sorted(same))
declined = Otherwise(); declined += 1
print(declined)
# Its class is then asked about `+` and `|` before the list, dict or set
# it keeps would be changed.
class DeclinedAdded(list):
    def __iadd__(self, other):
        return NotImplemented
    def __add__(self, other):
        return "added"
class DeclinedJoined(dict):
    def __ior__(self, other):
        return NotImplemented
    def __or__(self, other):
        return "joined"
class DeclinedUnion(set):
    def __ior__(self, other):
        return NotImplemented
    def __or__(self, other):
        return "union"
declined = same = DeclinedAdded([1]); declined += [2]
print(declined, same)
declined = same = DeclinedJoined(a=1); declined |= {"b": 2}
print(declined, same)
declined = same = DeclinedUnion([1]); declined |= {2}
print(declined, sorted(same))
# Two dicts joined are a new dict, the right one's value where both have a key.
class Titled(dict):
    pass
joined = Titled(a=1) | {"b": 2}
print({"a": 1, "b": 2} | {"b": 3, "c": 4}, {} | {"z": 0}, joined, type(joined).__name__, {"b": 2} | Titled(a=1))

# A deque within a bound keeps the last of what it is given, an object of a
# class deriving from it stays one, and what an iterable gave before it
# failed stays.
bounded = collections.deque([1, 2], maxlen=2); bounded *= 10**9
print(bounded, collections.deque([1, 2, 3], maxlen=2) * 10**9, 10**9 * collections.deque([1, 2, 3], maxlen=4))
bounded = collections.deque([1, 2, 3], maxlen=5); bounded *= 3
print(bounded, bounded * 0, bounded * -1, (bounded * 2).maxlen)
class Line(collections.deque):
    pass
print(Line([1]) + Line([2]), Line([1], 3) * 2, 2 * Line([1]), Line([1]).copy())
line = same = Line([1]); line += [2]; line *= 2
print(type(line).__name__, line is same, list(line))
def failing():
    yield 3
    raise ValueError("stop")
line = collections.deque([1, 2])
try:
    line += failing()
except ValueError:
    print(line)
line += line
print(line)
line = collections.deque([1, 2], maxlen=3); line += line
print(line)

# A deque is repeated a whole number of times, and a class deriving from
# it is copied, added to and repeated as iterating it gives it.
class Twice:
    def __index__(self):
        return 2
def repeated(count):
    try:
        return collections.deque([1]) * count
    except TypeError:
        return "TypeError"
print(repeated(-0.5), repeated(2.0), repeated("a"), repeated(None), repeated(True), repeated(Twice()))
try:
    collections.deque([]) * 1.5
except TypeError:
    print("TypeError")
line = collections.deque([1])
try:
    line *= 0.5
except TypeError:
    print(line)
class Fixed(collections.deque):
    def __iter__(self):
        return iter([42])
def kept(line):
    return list(collections.deque.__iter__(line))
fixed = Fixed([1, 2])
print(kept(fixed.copy()), type(fixed.copy()).__name__, kept(fixed + Fixed([7])), kept(fixed * 2), kept(2 * fixed))
fixed *= 2
print(kept(fixed), len(fixed), fixed == collections.deque([1, 2, 42]), fixed == collections.deque([42]), fixed)
fixed = Fixed([1, 2]); fixed += Fixed([5])
print(kept(fixed))
print(collections.deque([1]) == [1], [1] == collections.deque([1]), collections.deque([1]) != [1], collections.deque([1, 2]) == collections.deque([1, 2]), collections.deque([1]) != collections.deque([2]))
# A count of a class deriving from int is the int it keeps, whatever the
# class makes of converting it.
class Zeroed(int):
    def __int__(self):
        return 0
    def __index__(self):
        return 7
class Whole(int):
    pass
pair = collections.deque([1, 2])
print(pair * Zeroed(2), Zeroed(2) * pair, pair * Whole(3), pair * True, pair * False)
pair *= Zeroed(2)
print(pair, int(Zeroed(2)), int(Whole(3)), int.__index__(Zeroed(2)), int.__int__(Whole(3)), int.__index__(True))
bounded = collections.deque([1, 2, 3], 4)
bounded *= Zeroed(2)
print(bounded, [1, 2] * Zeroed(2), "ab" * Zeroed(2))
# A deque that holds itself is written once.
inner = collections.deque()
inner.append(inner)
print(inner, repr(inner), "%r" % (inner,), f"{inner!r}")
bounded = collections.deque([1], 3)
bounded.append(bounded)
print(bounded)
inner = collections.deque()
outer = collections.deque([inner])
inner.append(outer)
print(inner, outer)
inner = collections.deque()
inner.append([inner])
held = [collections.deque()]
held[0].append(held)
print(inner, held)
class Row(collections.deque):
    pass
row = Row()
row.append(row)
print(row, row)
class Silent(collections.deque):
    def __repr__(self):
        raise ValueError("no")
outer = collections.deque([Silent()])
try:
    print(outer)
except ValueError as error:
    print("ValueError", error)
outer.clear()
outer.append(outer)
print(outer, collections.deque([1]))
# A deque is equal to itself without being read.
class Unread(collections.deque):
    def __iter__(self):
        raise RuntimeError("read")
unread = Unread([1, 2])
print(unread == unread, unread != unread, unread == Unread([1]), unread != Unread([1]))
try:
    print(unread == Unread([1, 2]))
except RuntimeError as error:
    print("RuntimeError", error)
nan = float("nan")
same = collections.deque([nan])
print(same == same, same == collections.deque([nan]), same != same)
# An object that hashes as a value does and equals it is the same key:
# joined dicts keep the left one's key and the right one's value.
class Keyed:
    def __init__(self, value):
        self.value = value
    def __hash__(self):
        return hash(self.value)
    def __eq__(self, other):
        if isinstance(other, Keyed):
            return self.value == other.value
        return self.value == other
    def __repr__(self):
        return "Keyed(%r)" % (self.value,)
print({1: "old"} | {Keyed(1): "new"}, {Keyed(1): "old"} | {1: "new"}, {"a": "old"} | {Keyed("a"): "new"}, {Keyed("a"): "old"} | {"a": "new"})
print({Keyed(1): "old", "b": 1} | {Keyed(1): "new"}, {(1, 2): "old"} | {(Keyed(1), 2): "new"}, {(Keyed(1), 2): "old"} | {(1, 2): "new"}, {Keyed(1): "old", Keyed(2): "x"} | {1: "new", Keyed(2): "y"})
by_object = {Keyed(1): "old"}
by_value = {1: "new"}
print(by_object | by_value, by_value | by_object, by_object, by_value, by_object[1], by_value[Keyed(1)], by_object[Keyed(1)], 1 in by_object, Keyed(1) in by_value)
by_value |= by_object
by_object |= {1: "newer", Keyed(2): "two"}
print(by_value, by_object, by_object[2], by_object == {1: "newer", 2: "two"}, {1: 0} == {Keyed(1): 0}, {Keyed(1): 0, 2: 0} == {1: 0, Keyed(2): 0}, {Keyed(1): 0} == {2: 0})
print({1} == {Keyed(1)}, {Keyed(1)} == {1}, {1} | {Keyed(1)}, {Keyed(1)} | {1}, {Keyed(1)} - {1}, {1} - {Keyed(1)}, {1} ^ {Keyed(1)}, {1} <= {Keyed(1)}, {Keyed(1)} <= {1, 2}, {Keyed(1), 3} | {1, Keyed(3)})
# The same object a key of two dicts, after one was compared with a value's.
shared = Keyed(1)
first = {shared: 0}
second = {shared: 0}
print(first == {1: 0}, first == second, second == first, first | second, second | first, first.keys() == second.keys(), first.keys() | second.keys())
third = {shared: 0}
print({1: 0} == third, third == first, first == third, second == third, third | first | second, {shared} == set(first), set(first) == {shared}, {shared} | set(second))
apart = {Keyed(1): 0}
print(first == apart, apart == first, apart == {1: 0}, first == apart, apart | first, len(first | apart | second | third | {1: 5}))
paired = (shared, 2)
first = {paired: 0}
second = {paired: 0}
print(first == {(1, 2): 0}, first == second, second == first, first | second, {(1, 2): 0} | second, second == {(1, 2): 0})
# A stored key is not asked for its hash again when dicts are joined or
# compared.
class Once:
    def __init__(self, value):
        self.value = value
        self.asked = 0
    def __hash__(self):
        self.asked += 1
        if self.asked > 1:
            raise RuntimeError("asked again")
        return hash(self.value)
    def __eq__(self, other):
        return self.value == (other.value if isinstance(other, Once) else other)
    def __repr__(self):
        return "Once(%r)" % (self.value,)
once = Once(1)
stored = {once: 0}
print({1: 0} | stored, stored | {1: 5}, {1: 0} == stored, stored == {1: 0}, {2: 0} == stored, once.asked)
once = Once("a")
stored = {(once, 2): 0}
print({("a", 2): 1} | stored, stored | {("a", 2): 1}, stored == {("a", 2): 0}, once.asked)
stored = {Once(3)}
print({3} == stored, stored == {3}, {3} | stored, stored | {3}, stored - {3}, {3} <= stored)
# A key whose hash changed since it was stored is not the value it equals
# now.
moved = Keyed(1)
stored = {moved: 0}
moved.value = 2
print({2: 0} == stored, stored == {2: 0}, {1: 0} == stored, len({2: 0} | stored), len(stored | {2: 0}))
moved = Keyed(1)
stored = {moved: 0, Keyed(5): 0}
moved.value = 2
among = {Keyed(5): 0, 2: 0}
print(among == stored, stored == among, len(among | stored), len(stored | among))
