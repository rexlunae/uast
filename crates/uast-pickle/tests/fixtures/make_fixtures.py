"""Writes the pickles the uast-pickle tests read, with CPython's pickle.

Run from this directory with CPython 3.8 or later:
    python3 make_fixtures.py
Each case is written in every protocol, as NAME.pN.pickle. The tests read
each one and write its tree again, and the bytes must be these.
"""
import collections
import pickle


class Plain:
    def __init__(self, name, children=()):
        self.name = name
        self.children = list(children)


class Identifier(str):
    pass


class Tagged(list):
    def __init__(self, *items):
        super().__init__(items)
        self.tag = 'tag'


class Slotted:
    __slots__ = ('a', 'b')

    def __init__(self):
        self.a = 1
        self.b = [2]


class WithSetter:
    def __init__(self):
        self.value = 3

    def __reduce__(self):
        return (WithSetter, (), {'value': self.value}, None, None, _set_state)


def _set_state(obj, state):
    obj.__dict__.update(state)


class Outer:
    class Inner:
        class Deep:
            pass


def recursive_tuple():
    inner = []
    outer = (inner,)
    inner.append(outer)
    return outer


def recursive_list():
    a = []
    a.append(a)
    return a


def graph():
    leaf = Plain('leaf')
    root = Plain('root', [leaf, Plain('other', [leaf])])
    root.children.append(root)
    return root


class Node:
    def __init__(self, i, parent):
        self.identifier = 'node%d' % i
        self.parent = parent
        self.attributes = {'kind': 'interface', 'index': i}
        self.children = []


def frames():
    nodes = [Node(0, None)]
    for i in range(1, 7000):
        node = Node(i, nodes[i // 3])
        nodes[i // 3].children.append(node)
        nodes.append(node)
    return nodes[0]


CASES = {
    'scalars': [None, True, False, 0, 1, 255, 256, 65535, 65536, -1, -2**31, 2**31,
                2**63, -2**63 - 1, 2**200, -(2**200) + 7, 1.5, -0.0, float('inf'), 1e300],
    'strings': ['', 'a', 'é', '€', '\U0001f600', 'x' * 300, 'line\nbreak', 'back\\slash'],
    'bytes': [b'', b'abc', bytes(range(256)), b'y' * 300],
    'containers': {'t0': (), 't1': (1,), 't2': (1, 2), 't3': (1, 2, 3), 't4': (1, 2, 3, 4),
                   'list': [1, [2, [3]]], 'dict': {1: 'one', (2, 3): 'pair'},
                   'set': {1, 2, 3}, 'fs': frozenset({'a'}), 'one': [1], 'empty': {}},
    'shared': (lambda s: [s, s, {'k': s}])(['shared']),
    'batches': [list(range(2500)), {i: i for i in range(1001)}, set(range(1200))],
    'recursive_tuple': recursive_tuple(),
    'recursive_list': recursive_list(),
    'objects': graph(),
    'subclasses': [Identifier('name'), Tagged(1, 2), collections.OrderedDict(a=1)],
    'slots': Slotted(),
    'setter': WithSetter(),
    'big': ['z' * 70000, b'w' * 70000, list(range(30000))],
    'bytearray': bytearray(b'abc'),
    # One that holds nothing is made of nothing: `bytearray()`.
    'empty_bytearray': bytearray(),
    # Nested names, which protocols 0 to 3 spell as getattr(parent, name).
    'nested': [Outer.Inner.Deep, Outer.Inner, Outer.Inner.Deep, Outer],
    # Two objects with one state setter, and a setter named before its
    # object: the second setter comes from the memo.
    'shared_setter': [WithSetter(), WithSetter()],
    'setter_first': [_set_state, WithSetter()],
    'backslashes': ['\\u0041', '\\\\u0041', 'a\\', '\\U0001f600'],
    # Many small objects over several frames: CPython closes a frame as
    # the value after it starts, which is not always where one ends.
    'frames': frames(),
}

for name, value in CASES.items():
    # Frames only cut protocols 4 and 5, which is what 'big' is for.
    protocols = (4,) if name in ('big', 'frames') else range(pickle.HIGHEST_PROTOCOL + 1)
    for protocol in protocols:
        try:
            data = pickle.dumps(value, protocol)
        except Exception as error:  # a case some protocol cannot write
            print(f'{name} p{protocol}: {error}')
            continue
        with open(f'{name}.p{protocol}.pickle', 'wb') as f:
            f.write(data)
