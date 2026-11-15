"""What pickle.dumps writes, at every protocol, and what loads makes of it.

dumps_and_loads.out is what CPython 3.13 prints for this program: each
pickle in hex (the first 200 bytes of a longer one), then each value read
back. tests/pickle_module.rs runs it in the interpreter and compares.
"""
import collections, pickle

class Plain:
    def __init__(self, name, children=()):
        self.name = name
        self.children = list(children)

class Empty:
    pass

class Identifier(str):
    pass

class Tagged(list):
    def __init__(self, *items):
        super().__init__(items)
        self.tag = 'tag'

class Keyed(dict):
    pass

class Num(int):
    pass

class FS(frozenset):
    pass

class St:
    def __init__(self): self.v = 3
    def __getstate__(self): return {'v': self.v}
    def __setstate__(self, state): self.v = state['v'] * 2

class R:
    def __init__(self, n): self.n = n
    def __reduce__(self): return (R, (self.n,))

class WithSetter:
    def __init__(self):
        self.value = 3
    def __reduce__(self):
        return (WithSetter, (), {'value': self.value}, None, None, _set_state)

def _set_state(obj, state):
    obj.__dict__.update(state)

def graph():
    leaf = Plain('leaf')
    root = Plain('root', [leaf, Plain('other', [leaf])])
    root.children.append(root)
    return root

def recursive_tuple():
    inner = []
    outer = (inner,)
    inner.append(outer)
    return outer

shared = ['shared']
cases = [
    ('scalars', [None, True, False, 0, 1, 255, 256, 65535, 65536, -1, -2**31, 2**31, 2**63, -2**63 - 1, 1.5, -0.0, float('inf'), 1e300]),
    ('strings', ['', 'a', 'é', '€', 'x' * 300, 'line\nbreak', 'back\\slash', 'a', 'a']),
    ('bytes', [b'', b'abc', bytes(range(256)), b'y' * 300, b'abc']),
    ('containers', {'t0': (), 't1': (1,), 't2': (1, 2), 't3': (1, 2, 3), 't4': (1, 2, 3, 4), 'list': [1, [2, [3]]], 'dict': {1: 'one', (2, 3): 'pair'}, 'one': [1], 'empty': {}}),
    ('sets', [{1, 2, 3}, frozenset({'a'}), set(), frozenset()]),
    ('shared', [shared, shared, {'k': shared}]),
    ('batches', [list(range(2500)), {i: i for i in range(1001)}]),
    ('recursive_list', (lambda a: (a.append(a), a)[1])([])),
    ('recursive_tuple', recursive_tuple()),
    ('objects', graph()),
    ('empty object', Empty()),
    ('subclasses', [Identifier('name'), Tagged(1, 2), Keyed(a=1), Num(5)]),
    ('getstate', St()),
    ('reduce', R(7)),
    ('setter', WithSetter()),
    ('classes', [Plain, Identifier, len]),
]
for name, value in cases:
    for protocol in range(6):
        try:
            data = pickle.dumps(value, protocol)
        except Exception as e:
            print(name, protocol, 'error', type(e).__name__)
            continue
        print(name, protocol, len(data), data.hex() if len(data) < 400 else data[:200].hex())

def show(v, depth=0):
    t = type(v).__name__
    if depth > 3:
        return '...'
    if isinstance(v, Plain):
        return 'Plain(%s, %d children)' % (v.name, len(v.children))
    if isinstance(v, (St, R, WithSetter, Empty)):
        return t + repr(sorted((k, x) for k, x in vars(v).items()))
    if isinstance(v, dict):
        return t + '{' + ', '.join(show(k, depth + 1) + ': ' + show(x, depth + 1) for k, x in list(v.items())[:4]) + '}%d' % len(v)
    if isinstance(v, (list, tuple)):
        return t + '[' + ', '.join(show(x, depth + 1) for x in v[:4]) + ']%d%s' % (len(v), getattr(v, 'tag', ''))
    if isinstance(v, (set, frozenset)):
        return t + repr(sorted(v, key=repr)[:4])
    if isinstance(v, (str, bytes)) and len(v) > 12:
        return t + repr(v[:6]) + str(len(v))
    if isinstance(v, type) or callable(v):
        return 'global ' + v.__name__
    return t + ':' + repr(v)

for name, value in cases:
    for protocol in range(6):
        back = pickle.loads(pickle.dumps(value, protocol))
        print('back', name, protocol, show(back))
r = pickle.loads(pickle.dumps(recursive_tuple()))
print('recursive tuple holds itself:', r[0][0] is r)
g = pickle.loads(pickle.dumps(graph()))
print('graph shares its leaf and holds its root:', g.children[0] is g.children[1].children[0], g.children[2] is g)
