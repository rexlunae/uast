import collections, copy, copyreg, io, pickle


def t(name, f):
    try:
        print(name, f())
    except Exception as e:
        print(name, type(e).__name__, e)


# What the module holds.
print(type(copyreg.dispatch_table).__name__, complex in copyreg.dispatch_table)
print(sorted(copyreg.__all__))
print(copyreg.__newobj__.__name__, copyreg.__newobj_ex__.__name__, copyreg._reconstructor.__name__)
print(copyreg._reconstructor.__module__, copyreg.__newobj__.__module__)
t('not callable', lambda: copyreg.pickle(int, 3))
t('constructor', lambda: copyreg.constructor(3))
t('constructor ok', lambda: copyreg.constructor(int))


class P:
    def __init__(self, a):
        self.a = a


class Q:
    def __init__(self):
        self.x = 1
        self.y = [2]


class D(dict):
    pass


class Own:
    def __init__(self, n):
        self.n = n

    def __reduce_ex__(self, proto):
        return (Own, (self.n + 100,))


def reduce_p(p):
    return P, (p.a * 2,)


def reduce_d(d):
    return D, (), {'tag': 'registered'}, None, iter(sorted(d.items()))


# A registered function is asked before the object's own hooks, by pickle
# and by copy, for objects of exactly that class.
copyreg.pickle(P, reduce_p, P)
print(P in copyreg.dispatch_table, copyreg.dispatch_table[P] is reduce_p)
for proto in range(6):
    print(proto, pickle.loads(pickle.dumps(P(5), proto)).a, end='; ')
print()
print(copy.copy(P(5)).a, copy.deepcopy(P([1])).a)
print(pickle.loads(pickle.dumps([P(1), Q(), P(2)]))[2].a, pickle.loads(pickle.dumps(Q())).y)

copyreg.pickle(D, reduce_d)
d = D(b=2, a=1)
for made in (pickle.loads(pickle.dumps(d)), copy.copy(d), copy.deepcopy(d)):
    print(type(made).__name__, list(made.items()), made.tag)

copyreg.pickle(Own, lambda o: (Own, (o.n + 1,)))
print(pickle.loads(pickle.dumps(Own(1))).n, copy.copy(Own(1)).n)
del copyreg.dispatch_table[Own]
print(pickle.loads(pickle.dumps(Own(1))).n, copy.copy(Own(1)).n)


class Sub(P):
    pass


print(pickle.loads(pickle.dumps(Sub(5))).a, copy.copy(Sub(5)).a, type(copy.deepcopy(Sub(5))).__name__)

# A reduction function may name a global.
copyreg.pickle(Q, lambda q: 'THE_Q')
THE_Q = Q()
print(pickle.loads(pickle.dumps(THE_Q)) is THE_Q, copy.copy(THE_Q) is THE_Q, copy.deepcopy(THE_Q) is THE_Q)
del copyreg.dispatch_table[Q]

# A builtin type itself is not asked about.
copyreg.pickle(list, lambda l: (list, (['registered'],)))
print(pickle.loads(pickle.dumps([1])), copy.copy([1]), copy.deepcopy([1]))
del copyreg.dispatch_table[list]


# A pickler's own table is used in place of copyreg's.
class Mine(pickle.Pickler):
    dispatch_table = {P: lambda p: (P, ('mine',))}


def dumped(pickler, obj, proto=4):
    out = io.BytesIO()
    pickler(out, proto).dump(obj)
    return out.getvalue()


print(pickle.loads(dumped(Mine, P(5))).a, pickle.loads(dumped(pickle.Pickler, P(5))).a)
plain = pickle.Pickler(io.BytesIO(), 4)
print(hasattr(plain, 'dispatch_table'))
out = io.BytesIO()
own = pickle.Pickler(out, 2)
own.dispatch_table = collections.ChainMap({P: lambda p: (P, ('chained',))}, copyreg.dispatch_table)
own.dump(P(5))
print(pickle.loads(out.getvalue()).a)

# The functions a reduction names are copyreg's.
r = pickle.dumps(Q(), 1)
print(b'copy_reg' in r, b'_reconstructor' in r)
print(pickle.loads(b'ccopy_reg\n_reconstructor\n(c__main__\nQ\nc__builtin__\nobject\nNtR.').__class__.__name__)
print(pickle.loads(b'ccopyreg\n__newobj__\n(c__main__\nQ\ntR.').__class__.__name__)
print(copyreg._reconstructor(D, dict, {'k': 1}), type(copyreg._reconstructor(Q, object, None)).__name__)
print(type(copyreg.__newobj__(Q)).__name__, type(copyreg.__newobj_ex__(Q, (), {})).__name__)


# Slot names.
class S:
    __slots__ = ('a', '_b', '__c', '__d__')


class T(S):
    __slots__ = 'e'


class _U(T):
    __slots__ = ('__f', '__dict__', '__weakref__')


print(copyreg._slotnames(S), copyreg._slotnames(T), copyreg._slotnames(_U), copyreg._slotnames(Q))
print(S.__slotnames__, '__slotnames__' in Q.__dict__)

# Extension codes.
t('range', lambda: copyreg.add_extension('m', 'n', 0))
t('range', lambda: copyreg.add_extension('m', 'n', 0x80000000))
copyreg.add_extension('__main__', 'Q', 7)
copyreg.add_extension('__main__', 'Q', 7)
t('key taken', lambda: copyreg.add_extension('__main__', 'Q', 8))
t('code taken', lambda: copyreg.add_extension('__main__', 'P', 7))
copyreg.add_extension('__main__', 'D', 300)
copyreg.add_extension('__main__', 'reduce_p', 70000)
print(copyreg._extension_registry, copyreg._inverted_registry)
for proto in range(6):
    data = pickle.dumps([Q, D, reduce_p, Q(), Q], proto)
    made = pickle.loads(data)
    print(proto, len(data), data if proto in (2, 4) else '',
          made[0] is Q, made[1] is D, made[2] is reduce_p, type(made[3]) is Q, made[4] is Q)
print(sorted(copyreg._extension_cache))
print(pickle.dumps(Q, 2), pickle.dumps(D, 2), pickle.dumps(reduce_p, 2))
t('unregistered', lambda: pickle.loads(b'\x80\x02\x82\x09.'))
t('zero', lambda: pickle.loads(b'\x80\x02\x82\x00.'))


class Finder(pickle.Unpickler):
    def find_class(self, module, name):
        print('find_class', module, name)
        return super().find_class(module, name)


copyreg.clear_extension_cache()
print(copyreg._extension_cache)
print(Finder(io.BytesIO(pickle.dumps([Q, Q], 2))).load() == [Q, Q])
print(Finder(io.BytesIO(pickle.dumps(D, 2))).load() is D, sorted(copyreg._extension_cache))
t('remove other', lambda: copyreg.remove_extension('__main__', 'Q', 8))
copyreg.remove_extension('__main__', 'Q', 7)
copyreg.remove_extension('__main__', 'D', 300)
copyreg.remove_extension('__main__', 'reduce_p', 70000)
print(copyreg._extension_registry, copyreg._inverted_registry, copyreg._extension_cache)
print(b'\x82' in pickle.dumps(Q, 2), pickle.loads(pickle.dumps(Q, 2)) is Q)
