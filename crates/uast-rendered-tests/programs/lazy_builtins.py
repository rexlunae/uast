"""enumerate, zip, map, filter and reversed give each element when it is
asked for, and the built-ins that look at each element go a step at a time."""
import itertools

def tell(name, f):
    try:
        print(name, f())
    except Exception as e:
        print(name, type(e).__name__, e)

def count():
    n = 0
    while True:
        yield n
        n += 1

calls = []
def noted(tag):
    def f(*a):
        calls.append((tag,) + a)
        return a[0] if len(a) == 1 else a
    return f

# What they are.
for made in (enumerate([1]), zip([1]), map(str, [1]), filter(None, [1])):
    print(type(made).__name__, type(made) is type(made), iter(made) is made,
          bool(made), isinstance(made, (enumerate, zip, map, filter)))
print(type(enumerate([])) is enumerate, type(zip()) is zip, type(map(str, [])) is map,
      type(filter(None, [])) is filter)
print(isinstance(zip(), zip), isinstance(zip(), map), isinstance([], zip),
      isinstance(enumerate, type), isinstance(zip, type))
tell('len zip', lambda: len(zip([1])))
tell('len map', lambda: len(map(str, [1])))
tell('len filter', lambda: len(filter(None, [1])))
tell('len enumerate', lambda: len(enumerate([1])))
tell('index zip', lambda: zip([1])[0])
tell('index map', lambda: map(str, [1])[0])
tell('index enumerate', lambda: enumerate([1])[0])
tell('index filter', lambda: filter(None, [1])[0])

# One at a time, and once.
m = map(noted('m'), [1, 2, 3])
print(calls, next(m), calls, list(m), list(m), calls)
calls.clear()
f = filter(noted('f'), [0, 1, 0, 2])
print(next(f), calls, next(f), calls, next(f, 'none'), next(f, 'none'))
calls.clear()
e = enumerate('abc', 5)
print(next(e), list(e), list(e), next(e, 'none'))
z = zip('ab', [1, 2, 3])
print(next(z), list(z), list(z))
tell('next done', lambda: next(zip()))
tell('next map done', lambda: next(map(str, [])))
tell('next filter done', lambda: next(filter(None, [0])))
tell('next enumerate done', lambda: next(enumerate([])))

# Sources with no end.
print(list(zip(count(), 'abc')), list(zip('abc', count())))
print(list(itertools.islice(map(lambda n: n * n, count()), 5)))
print(list(itertools.islice(filter(lambda n: n % 3 == 0, count()), 4)))
print(list(itertools.islice(enumerate(count(), 10), 3)))
print(next(filter(lambda n: n > 10, count())), next(map(lambda n: n + 1, count())))
print(any(map(lambda n: n > 3, count())), all(map(lambda n: n < 3, count())))
print(5 in map(lambda n: n, count()))
for n, c in zip(count(), 'xyz'):
    print(n, c, end=' ')
print()

# What is left when one source runs out.
a, b = iter([1, 2, 3]), iter('xy')
print(list(zip(a, b)), list(a), list(b))
a, b = iter('xy'), iter([1, 2, 3])
print(list(zip(a, b)), list(a), list(b))
a, b = iter([1, 2, 3]), iter('xy')
print(list(map(lambda p, q: (p, q), a, b)), list(a), list(b))
a = iter([1, 2, 3, 4])
thrice = [iter('abcdef')] * 3
print(list(zip(a, a)), list(zip(*thrice)))

# Strict.
tell('strict even', lambda: list(zip('ab', [1, 2], strict=True)))
tell('strict short 2', lambda: list(zip('ab', [1], strict=True)))
tell('strict long 2', lambda: list(zip('a', [1, 2], strict=True)))
tell('strict short 3', lambda: list(zip('ab', [1, 2], 'x', strict=True)))
tell('strict long 3', lambda: list(zip('a', [1], 'xy', strict=True)))
tell('strict long 2 of 3', lambda: list(zip('a', [1, 2], 'xy', strict=True)))
tell('strict one', lambda: list(zip('ab', strict=True)))
tell('strict none', lambda: list(zip(strict=True)))
tell('strict false', lambda: list(zip('ab', [1], strict=False)))
tell('strict odd', lambda: list(zip('ab', [1], strict=[])))

# Several and none.
print(list(zip()), list(zip('ab')), list(map(lambda *a: a, 'ab', 'cd', 'ef')))
print(list(map(pow, [2, 3], [3, 2])), list(map(str.upper, 'ab')), list(map(len, ['a', 'bb'])))
print(list(filter(None, [0, 1, '', 'a', [], [0], None])), list(filter(str.isdigit, 'a1b2')))
print(list(filter(lambda c: c != 'b', 'abc')), list(enumerate([])), list(enumerate('ab', -1)))
print(list(enumerate('ab', start=3)), list(enumerate(iterable='ab')))
print(dict(zip('ab', [1, 2])), dict(enumerate('ab')), sorted(zip([2, 1], 'ab')))
print(max(map(abs, [-3, 2])), sum(map(int, '123')), ','.join(map(str, [1, 2])))
p, q = map(int, '1 2'.split())
starred = list(map(str, [1, 2]))
print(p, q, starred, (lambda *a: a)(*zip('ab', 'cd')))
print([(n, x, y) for n, (x, y) in enumerate(zip('ab', 'cd'))])
print(list(zip(*[(1, 'a'), (2, 'b')])), tuple(map(list, zip('ab', 'cd'))))
print(list(map(lambda p: p[0], enumerate('ab'))), list(zip(map(str, [1, 2]), filter(None, [0, 3, 4]))))
print(set(map(abs, [-1, 1, 2])) == {1, 2}, list(enumerate(zip('ab', map(ord, 'ab')))))

# What they refuse.
tell('zip int', lambda: zip(1))
tell('zip second int', lambda: zip([1], 2))
tell('enumerate int', lambda: enumerate(5))
tell('map int', lambda: map(str, 5))
tell('filter int', lambda: filter(None, 5))
tell('map one', lambda: map(str))
tell('map none', lambda: map())
tell('filter one', lambda: filter(None))
tell('enumerate none', lambda: enumerate())
tell('enumerate start', lambda: enumerate([], 'a'))
tell('enumerate float', lambda: enumerate([], 1.5))
tell('map not callable', lambda: list(map(5, [1])))
tell('filter not callable', lambda: list(filter(5, [1])))
tell('map raises', lambda: list(map(lambda n: 1 // n, [1, 0])))
tell('zip word', lambda: zip('ab', strict=True, other=1))

# Errors a source raises come out, and it goes on after.
def breaks():
    yield 1
    raise KeyError('k')
m = map(str, breaks())
print(next(m))
tell('map source raises', lambda: next(m))
tell('map after', lambda: next(m, 'none'))
m = map(lambda n: 1 // n, [1, 0, 2])
print(next(m))
tell('map function raises', lambda: next(m))
print(next(m), next(m, 'none'))

class Index:
    def __index__(self):
        return 7
print(list(enumerate('a', Index())), list(enumerate('a', True)))

# reversed.
import collections

# A list is read from the back as it is at each step.
items = [1, 2, 3, 4]
r = reversed(items)
print(next(r), iter(r) is r, bool(r))
items.append(5)
print(next(r), next(r))
items.pop(); items.pop(); items.pop(); items.pop()
print(items, next(r, 'none'), next(r, 'none'))
items.extend([7, 8, 9])
print(next(r, 'none'), list(r))

items = [1, 2, 3]
r = reversed(items)
del items[:]
print(list(r), list(r))
items = [1, 2, 3]
r = reversed(items)
print(next(r))
items[1] = 'two'
items[0] = 'one'
print(list(r), list(r))
items = [1, 2, 3]
r = reversed(items)
items.clear()
items.extend('abcdef')
print(list(r))
items = [3, 1, 2]
out = []
for n in reversed(items):
    out.append(n)
    if n == 2:
        items.insert(0, 9)
print(out, items)
print(list(reversed([])), list(reversed([1])), sorted(reversed([2, 1])), 2 in reversed([1, 2, 3]))

# What does not change.
print(list(reversed((1, 2, 3))), list(reversed('abc')), list(reversed(b'ab')), list(reversed(range(4))))
print(list(reversed({'a': 1, 'b': 2})), list(reversed({'a': 1, 'b': 2}.keys())),
      list(reversed({'a': 1, 'b': 2}.values())), list(reversed({'a': 1, 'b': 2}.items())))
print(''.join(reversed('abc')), tuple(reversed((1,))), list(reversed(range(0))), list(reversed(range(1, 10, 3))))
r = reversed((1, 2))
print(next(r), next(r), next(r, 'none'), iter(r) is r)
print(list(reversed(collections.OrderedDict(a=1, b=2))), list(reversed(collections.deque([1, 2, 3]))))
print(list(reversed(bytearray(b'abc'))), list(reversed(memoryview(b'ab'))))

# A class's own way, and the sequence way.
class Own:
    def __reversed__(self):
        return iter('own')
class OwnValue:
    def __reversed__(self):
        return 5
class Refuses:
    __reversed__ = None
    def __len__(self): return 1
    def __getitem__(self, n): return n
class Seq:
    def __init__(self):
        self.asked = []
    def __len__(self):
        return 3
    def __getitem__(self, n):
        self.asked.append(n)
        return n * 10
class Short(Seq):
    def __getitem__(self, n):
        self.asked.append(n)
        if n == 1:
            raise IndexError
        return n
class OnlyLen:
    def __len__(self): return 1
class OnlyItem:
    def __getitem__(self, n): return n
class Lists(list):
    pass
class ListsOwn(list):
    def __reversed__(self):
        return iter(['mine'])
class Texts(str):
    pass
class Tuples(tuple):
    pass
print(list(reversed(Own())), reversed(OwnValue()))
tell('refuses', lambda: reversed(Refuses()))
s = Seq()
r = reversed(s)
print(s.asked, next(r), s.asked, list(r), s.asked, list(r), s.asked, type(r).__name__, iter(r) is r)
s = Short()
r = reversed(s)
print(list(r), s.asked, list(r), s.asked)
tell('only len', lambda: reversed(OnlyLen()))
tell('only item', lambda: reversed(OnlyItem()))
own = Lists([1, 2, 3])
r = reversed(own)
own.append(4)
print(list(r), list(reversed(ListsOwn([1]))), list(reversed(Texts('ab'))), list(reversed(Tuples((1, 2)))))

# What has no order to go back through.
def gen():
    yield 1
tell('set', lambda: reversed({1, 2}))
tell('frozenset', lambda: reversed(frozenset()))
tell('generator', lambda: reversed(gen()))
tell('zip', lambda: reversed(zip()))
tell('map', lambda: reversed(map(str, [])))
tell('enumerate', lambda: reversed(enumerate([])))
tell('int', lambda: reversed(5))
tell('none', lambda: reversed(None))
tell('function', lambda: reversed(len))

# Built-ins that run the program's code for each element.
class Grows:
    """An element that adds another to the list it is in when it is asked."""
    def __init__(self, n, items, upto=3):
        self.n = n
        self.items = items
        self.upto = upto
    def more(self):
        if self.n < self.upto:
            self.items.append(Grows(self.n + 1, self.items, self.upto))
    def __hash__(self):
        self.more()
        return self.n
    def __eq__(self, other):
        return isinstance(other, Grows) and self.n == other.n
    def __bool__(self):
        self.more()
        return False
    def __add__(self, other):
        self.more()
        return self.n + other
    def __radd__(self, other):
        self.more()
        return self.n + other
    def __lt__(self, other):
        self.more()
        return self.n < other.n
    def __gt__(self, other):
        self.more()
        return self.n > other.n
    def __index__(self):
        self.more()
        return self.n
    def __repr__(self):
        return 'G%d' % self.n

def fresh(upto=3):
    items = []
    items.append(Grows(0, items, upto))
    return items

def show(name, f):
    for over in ('list', 'iter'):
        items = fresh()
        source = items if over == 'list' else iter(items)
        try:
            result = f(source)
            if isinstance(result, (set, frozenset)):
                result = sorted(g.n for g in result)
            elif isinstance(result, dict):
                result = sorted((k.n if isinstance(k, Grows) else k) for k in result)
            print(name, over, result, len(items))
        except Exception as e:
            print(name, over, type(e).__name__, e, len(items))

show('set', set)
show('frozenset', frozenset)
show('set.update', lambda s: (lambda t: (t.update(s), t)[1])(set()))
show('set.union', lambda s: set().union(s))
show('set.intersection', lambda s: set().intersection(s))
show('set.difference', lambda s: set().difference(s))
show('set.issuperset', lambda s: set().issuperset(s))
show('set.isdisjoint', lambda s: set().isdisjoint(s))
show('dict.fromkeys', dict.fromkeys)
show('dict pairs', lambda s: dict((g, 1) for g in s))
show('any', any)
show('all', lambda s: all(not g for g in s))
show('sum', lambda s: sum(s))
show('min', lambda s: min(s).n)
show('max', lambda s: max(s).n)
show('min key', lambda s: min(s, key=lambda g: (g.more(), g.n)[1]).n)
show('max key', lambda s: max(s, key=lambda g: (g.more(), g.n)[1]).n)
show('sorted', lambda s: sorted(s))
show('sorted key', lambda s: sorted(s, key=lambda g: (g.more(), g.n)[1]))
show('list', lambda s: list(s))
show('tuple', lambda s: tuple(s))
show('bytes', lambda s: bytes(s))
show('bytearray', lambda s: bytearray(s))
show('in', lambda s: Grows(9, []) in s)
show('count', lambda s: s.count(Grows(2, [])) if isinstance(s, list) else None)
show('filter', lambda s: list(filter(lambda g: (g.more(), True)[1], s)))
show('map', lambda s: list(map(lambda g: (g.more(), g.n)[1], s)))
show('enumerate', lambda s: [(n, (g.more(), g.n)[1]) for n, g in enumerate(s)])
show('zip', lambda s: [(g.more(), g.n)[1] for g, in zip(s)])
import functools
show('reduce', lambda s: functools.reduce(lambda a, g: (g.more(), a + g.n)[1], s, 0))
show('unpack', lambda s: [(g.more(), g.n)[1] for g in [*s]])
show('extend', lambda s: (lambda t: (t.extend(s), len(t))[1])([]))
show('join', lambda s: ','.join(str(g.n) for g in s))
show('dict update', lambda s: (lambda d: (d.update((g, 1) for g in s), d)[1])({}))


def say(label, f):
    try:
        print(label, repr(f()))
    except Exception as e:
        print(label, type(e).__name__, e)

# A length is a whole number, not below zero, that an index holds.
class S:
    def __init__(self, n): self.n = n
    def __len__(self): return self.n
    def __getitem__(self, k): return k
say("rev neg", lambda: list(reversed(S(-1))))
say("rev str len", lambda: list(reversed(S("2"))))
say("rev float len", lambda: list(reversed(S(2.0))))
say("rev bool len", lambda: list(reversed(S(True))))
class Ix:
    def __index__(self): return 2
say("rev index len", lambda: list(reversed(S(Ix()))))
say("rev big", lambda: reversed(S(2**70)) is not None)
say("rev ok", lambda: list(reversed(S(3))))
say("len neg", lambda: len(S(-1)))

# What is looked for in an iterator is compared, never hashed.
class X:
    __hash__ = None
    def __eq__(self, other): return self is other
x = X()
say("in map", lambda: x in map(lambda y: y, [x]))
say("in filter", lambda: x in filter(None, [1, x]))
say("in zip", lambda: (x, 1) in zip([x], [1]))
say("in enumerate", lambda: [1] in enumerate([[1]]))
say("list in map", lambda: [1] in map(list, [(1,)]))
say("in reversed", lambda: x in reversed([x]))
say("in iter", lambda: x in iter([x]))
say("in gen", lambda: x in (y for y in [x]))
say("dict in map", lambda: {} in map(dict, [()]))
say("in list", lambda: x in [x])
say("in set", lambda: x in {1})

# What enumerate takes by name.
say("enum twice", lambda: list(enumerate("ab", iterable="cd")))
say("enum start twice", lambda: list(enumerate("ab", 1, start=2)))
say("enum kw both", lambda: list(enumerate(start=1, iterable="ab")))
say("enum none", lambda: list(enumerate()))
say("enum start only", lambda: list(enumerate(start=1)))
say("enum 3", lambda: list(enumerate("a", 1, 2)))
say("enum bad start", lambda: list(enumerate("a", "x")))
say("enum float start", lambda: list(enumerate("a", 1.0)))

# StopIteration raised while an element is made ends the iterator.
def stop_at_one(n):
    if n == 1:
        raise StopIteration
    return n
m = map(stop_at_one, [0, 1, 2])
say("map 0", lambda: next(m))
say("map stop default", lambda: next(m, "end"))
say("map after", lambda: next(m))
say("map list", lambda: list(map(stop_at_one, [0, 1, 2])))
f = filter(stop_at_one, [2, 1, 3])
say("filter 0", lambda: next(f))
say("filter stop default", lambda: next(f, "end"))
say("filter after", lambda: next(f))
say("filter for", lambda: [v for v in filter(stop_at_one, [2, 1, 3])])
class T:
    def __bool__(self): raise StopIteration
say("filter truth", lambda: list(filter(None, [1, T(), 2])))
say("filter truth next", lambda: next(filter(None, [T(), 2]), "end"))
say("zip of map", lambda: list(zip(map(stop_at_one, [0, 1, 2]), "abc")))
say("enumerate of map", lambda: list(enumerate(map(stop_at_one, [0, 1, 2]))))
say("in map stop", lambda: 2 in map(stop_at_one, [0, 1, 2]))
say("any stop", lambda: any(map(stop_at_one, [0, 1, 2])))
say("sum stop", lambda: sum(map(stop_at_one, [0, 1, 2])))
say("set stop", lambda: set(map(stop_at_one, [0, 1, 2])))
say("dict stop", lambda: dict(map(lambda n: (stop_at_one(n), n), [0, 1, 2])))
say("max stop", lambda: max(map(stop_at_one, [0, 1, 2])))
say("sorted stop", lambda: sorted(map(stop_at_one, [2, 0, 1, 5])))
say("join stop", lambda: "".join(map(lambda n: str(stop_at_one(n)), [0, 1, 2])))
def gen():
    yield from map(stop_at_one, [0, 1, 2])
say("yield from stop", lambda: list(gen()))
def gen2():
    for v in map(stop_at_one, [0, 1, 2]):
        yield v
say("for in gen stop", lambda: list(gen2()))
def gen3():
    yield stop_at_one(1)
say("gen raising stop", lambda: list(gen3()))
say("map over gen raising", lambda: list(map(str, gen3())))
def key_stop(v):
    raise StopIteration
say("min key stop", lambda: min([1, 2], key=key_stop))
say("sorted key stop", lambda: sorted([1, 2], key=key_stop))
class It:
    def __iter__(self): return self
    def __next__(self): raise StopIteration("done", 5)
say("map over It", lambda: list(map(str, It())))
say("unpack stop", lambda: (lambda a, b, c: a)(*map(stop_at_one, [0, 1, 2])))
def keyerr(n):
    raise KeyError(n)
say("map keyerror", lambda: next(map(keyerr, [1]), "end"))

# A generator is gone through as far as what is looked for.
say("int in gen", lambda: 1 in (y for y in [1]))
g = (y for y in [1, 2, 3])
say("gen partial", lambda: (2 in g, list(g)))
say("not in gen", lambda: x not in (y for y in [1]))

import struct, io, csv, os, collections, tempfile, shutil, types

# A source that is an iterator already is not read ahead.
def after(make_lazy, source):
    lazy = make_lazy(source)
    first = next(source, "none")
    return first, list(lazy)
records = lambda: struct.iter_unpack("<B", b"\x01\x02\x03")
say("map struct", lambda: after(lambda s: map(lambda r: r[0], s), records()))
say("enumerate struct", lambda: after(enumerate, records()))
say("zip struct", lambda: after(lambda s: zip(s, "abc"), records()))
say("filter struct", lambda: after(lambda s: filter(None, s), records()))
say("iter struct", lambda: (lambda s: iter(s) is s)(records()))
say("map csv", lambda: after(lambda s: map(tuple, s), csv.reader(["a,b", "c,d", "e,f"])))
say("map chain", lambda: after(lambda s: map(str, s), itertools.chain([1, 2], [3])))
say("map count", lambda: (lambda s: (lambda lazy: (next(s), next(lazy), next(s)))(map(str, s)))(itertools.count()))
say("map gen", lambda: after(lambda s: map(str, s), (n for n in [1, 2, 3])))
say("map iter list", lambda: after(lambda s: map(str, s), iter([1, 2, 3])))
say("map iter tuple", lambda: after(lambda s: map(str, s), iter((1, 2, 3))))
say("map iter str", lambda: after(lambda s: map(str, s), iter("abc")))
say("map iter dict", lambda: after(lambda s: map(str, s), iter({"a": 1, "b": 2})))
say("map iter set", lambda: after(lambda s: map(str, s), iter({7})))
say("map iter range", lambda: after(lambda s: map(str, s), iter(range(3))))
say("map iter bytes", lambda: after(lambda s: map(str, s), iter(b"ab")))
say("map dict items iter", lambda: after(lambda s: map(str, s), iter({"a": 1, "b": 2}.items())))
say("map reversed", lambda: after(lambda s: map(str, s), reversed([1, 2, 3])))
say("map reversed tuple", lambda: after(lambda s: map(str, s), reversed((1, 2, 3))))
say("map enumerate", lambda: after(lambda s: map(str, s), enumerate("ab")))
say("map zip", lambda: after(lambda s: map(str, s), zip("ab", "cd")))
say("map deque iter", lambda: after(lambda s: map(str, s), iter(collections.deque([1, 2, 3]))))
d = tempfile.mkdtemp()
open(os.path.join(d, "a"), "w").close(); open(os.path.join(d, "b"), "w").close()
say("map scandir", lambda: (lambda s: (lambda lazy: (next(s) is not None, len(list(lazy))))(map(lambda e: e.name, s)))(os.scandir(d)))
shutil.rmtree(d)
say("scandir cleaned", lambda: os.path.exists(d))
say("map islice", lambda: after(lambda s: map(str, s), itertools.islice([1, 2, 3, 4], 3)))
say("map callable iter", lambda: after(lambda s: map(str, s), iter(iter([1, 2, 3, 0]).__next__, 0)))

# __class__ is what type() gives.
say("class", lambda: [x.__class__ is t for x, t in ((map(str, ""), map), (zip(), zip), (enumerate(""), enumerate), (filter(None, ""), filter))])
say("type name", lambda: [type(x).__name__ for x in (map(str, ""), zip(), enumerate(""), filter(None, ""), (n for n in ()))])

# A generator's type is a type like the others, and is not what a program
# binds types.GeneratorType to afterwards.
g = (n for n in ())
say("generator class", lambda: (g.__class__ is type(g), g.__class__ is types.GeneratorType, isinstance(g.__class__, type), issubclass(g.__class__, object), type(type(g)) is type))
say("generator class shown", lambda: (repr(type(g)), g.__class__.__name__, isinstance(g, type(g)), isinstance(1, type(g))))
say("generator class called", lambda: types.GeneratorType())
say("kinds", lambda: [(isinstance(t, type), issubclass(t, object), t.__name__) for t in (types.FunctionType, types.MethodType, types.BuiltinFunctionType, types.NoneType)])
say("kinds twice named", lambda: (types.LambdaType is types.FunctionType, types.BuiltinMethodType is types.BuiltinFunctionType))
say("own types derive", lambda: [issubclass(t, object) for t in (int, str, bytes, float, bool, list, tuple, dict, set, frozenset, type, map, zip, enumerate, filter)])
say("none class", lambda: (None.__class__ is types.NoneType, isinstance(None.__class__, type), issubclass(type(None), object)))
def plain(): pass
class Holder:
    def m(self): pass
say("function class", lambda: (plain.__class__ is types.FunctionType, (lambda: 0).__class__ is type(plain), len.__class__ is types.BuiltinFunctionType, [].append.__class__ is type(len), int.__class__ is type, plain.__class__.__name__))
say("method class", lambda: (Holder().m.__class__ is types.MethodType, Holder.m.__class__ is types.FunctionType, type(Holder().m) is Holder().m.__class__))
kept = types.GeneratorType
types.GeneratorType = int
say("generator class, name bound again", lambda: (g.__class__ is kept, type(g) is kept, g.__class__.__name__))
del types.GeneratorType
say("generator class, name deleted", lambda: (g.__class__ is kept, type(g) is kept))
types.GeneratorType = kept
say("isinstance class", lambda: isinstance(zip(), zip().__class__))
say("gen class", lambda: (n for n in ()).__class__ is type((n for n in ())))
say("dir has", lambda: [hasattr(map(str, ""), n) for n in ("__next__", "__iter__", "__len__", "__getitem__", "__class__")])

# __reversed__ is found and bound as a special method is.
class St:
    @staticmethod
    def __reversed__():
        return iter("static")
class Cl:
    @classmethod
    def __reversed__(cls):
        return iter(cls.__name__)
class Pr:
    @property
    def __reversed__(self):
        return lambda: iter("prop")
class Inst:
    def __init__(self):
        self.__reversed__ = lambda: iter("instance")
    def __len__(self): return 2
    def __getitem__(self, n): return "ab"[n]
class Call:
    class R:
        def __call__(self):
            return iter("callable")
    __reversed__ = R()
class Bad:
    __reversed__ = 5
class Sub(St):
    pass
class NotIter:
    def __reversed__(self):
        return 5
say("static", lambda: "".join(reversed(St())))
say("classmethod", lambda: "".join(reversed(Cl())))
say("property", lambda: "".join(reversed(Pr())))
say("instance attr", lambda: "".join(reversed(Inst())))
say("callable object", lambda: "".join(reversed(Call())))
say("not callable", lambda: reversed(Bad()))
say("inherited static", lambda: "".join(reversed(Sub())))
say("returns int", lambda: reversed(NotIter()))
