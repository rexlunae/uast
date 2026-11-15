import io
import pickle


def _set_state(obj, state):
    obj.__dict__.update(state)


class WithSetter:
    def __init__(self, value=3):
        self.value = value

    def __reduce__(self):
        return (WithSetter, (), {'value': self.value}, None, None, _set_state)


class SeesOwner:
    def __init__(self, owner):
        self.owner = owner

    def __setstate__(self, state):
        print('owner has', len(state['owner']), 'items while built')
        self.__dict__.update(state)


class Outer:
    class Inner:
        class Deep:
            pass


class Lazy:
    def __reduce__(self):
        return (list, (), None, self.items())

    def items(self):
        box = [0]
        yield box
        for k in range(999):
            yield k
        # Taken with the second batch, after the first was saved.
        box.append(1)
        yield 'end'


class Restricted(pickle.Unpickler):
    def find_class(self, module, name):
        print('find_class', module, name)
        if name in ('set', 'frozenset', 'bytearray', 'getattr', 'encode'):
            raise pickle.UnpicklingError('forbidden: %s.%s' % (module, name))
        return super().find_class(module, name)


# Objects sharing a state setter, and a setter named before its object.
for protocol in range(6):
    a, b = pickle.loads(pickle.dumps([WithSetter(1), WithSetter(2)], protocol))
    f, c = pickle.loads(pickle.dumps([_set_state, WithSetter(5)], protocol))
    print('setters', protocol, a.value, b.value, f is _set_state, c.value)

# A list's items are appended after each is built.
owner = []
owner.append(SeesOwner(owner))
back = pickle.loads(pickle.dumps(owner, 2))
print('owner back', len(back), back[0].owner is back)

# Nested classes, as CPython writes them at each protocol (the
# interpreter's own __qualname__ is a class's plain name, so the bytes are
# CPython's).
NESTED = {0: '286c70300a635f5f6275696c74696e5f5f0a676574617474720a70310a2867310a28635f5f6d61696e5f5f0a4f757465720a56496e6e65720a70320a745256446565700a70330a745270340a6167310a28635f5f6d61696e5f5f0a4f757465720a56496e6e65720a70350a745270360a6167340a61635f5f6d61696e5f5f0a4f757465720a70370a612e', 1: '5d710028635f5f6275696c74696e5f5f0a676574617474720a710128680128635f5f6d61696e5f5f0a4f757465720a5805000000496e6e657271027452580400000044656570710374527104680128635f5f6d61696e5f5f0a4f757465720a5805000000496e6e65727105745271066804635f5f6d61696e5f5f0a4f757465720a7107652e', 2: '80025d710028635f5f6275696c74696e5f5f0a676574617474720a71016801635f5f6d61696e5f5f0a4f757465720a5805000000496e6e6572710286525804000000446565707103865271046801635f5f6d61696e5f5f0a4f757465720a5805000000496e6e65727105865271066804635f5f6d61696e5f5f0a4f757465720a7107652e', 3: '80035d710028636275696c74696e730a676574617474720a71016801635f5f6d61696e5f5f0a4f757465720a5805000000496e6e6572710286525804000000446565707103865271046801635f5f6d61696e5f5f0a4f757465720a5805000000496e6e65727105865271066804635f5f6d61696e5f5f0a4f757465720a7107652e', 4: '80049545000000000000005d94288c085f5f6d61696e5f5f948c104f757465722e496e6e65722e4465657094939468018c0b4f757465722e496e6e6572949394680368018c054f75746572949394652e', 5: '80059545000000000000005d94288c085f5f6d61696e5f5f948c104f757465722e496e6e65722e4465657094939468018c0b4f757465722e496e6e6572949394680368018c054f75746572949394652e'}
NESTED_INNER = {0: '635f5f6275696c74696e5f5f0a676574617474720a70300a28635f5f6d61696e5f5f0a4f757465720a56496e6e65720a70310a745270320a2e', 1: '635f5f6275696c74696e5f5f0a676574617474720a710028635f5f6d61696e5f5f0a4f757465720a5805000000496e6e65727101745271022e', 2: '8002635f5f6275696c74696e5f5f0a676574617474720a7100635f5f6d61696e5f5f0a4f757465720a5805000000496e6e65727101865271022e', 3: '8003636275696c74696e730a676574617474720a7100635f5f6d61696e5f5f0a4f757465720a5805000000496e6e65727101865271022e', 4: '8004951c000000000000008c085f5f6d61696e5f5f948c0b4f757465722e496e6e65729493942e', 5: '8005951c000000000000008c085f5f6d61696e5f5f948c0b4f757465722e496e6e65729493942e'}
for protocol in range(6):
    back = pickle.loads(bytes.fromhex(NESTED[protocol]))
    print('nested back', protocol, back[0] is Outer.Inner.Deep, back[1] is Outer.Inner,
          back[2] is back[0], back[3] is Outer)

# A reducer's items are taken a batch at a time.
for protocol in (2, 4):
    data = pickle.dumps(Lazy(), protocol)
    print('lazy', protocol, len(data), data[:40].hex(), data[-40:].hex())
    back = pickle.loads(data)
    print('lazy back', protocol, back[0], back[-1], len(back))

# An unpickler that restricts its globals sees those of an older
# protocol's spelling of a set, bytes and a nested class.
for value in ({1, 2}, frozenset({3}), b'xy', bytearray(b'z'), Outer.Inner):
    for protocol in (0, 2, 3, 4, 5):
        if value is Outer.Inner:
            data = bytes.fromhex(NESTED_INNER[protocol])
        else:
            data = pickle.dumps(value, protocol)
        try:
            back = Restricted(io.BytesIO(data)).load()
            print('restricted', protocol, type(back).__name__, 'loaded')
        except pickle.UnpicklingError as error:
            print('restricted', protocol, 'refused:', error)

# Protocol 0 text: only an odd run of backslashes starts an escape.
for data in (b'V\\\\u0041\np0\n.', b'V\\\\\\u0041\np0\n.', b'V\\\\u00\np0\n.', b'Va\\\\\np0\n.'):
    print('escapes', repr(pickle.loads(data)))

# A bytearray, as each protocol spells it.
for protocol in range(6):
    print('bytearray', protocol, pickle.dumps(bytearray(b'abc'), protocol).hex())

# A class of the program named bytearray, extending it, keeps its state.
class bytearray(bytearray):
    pass

for protocol in range(6):
    mine = bytearray(b'ab')
    mine.tag = 'mine'
    back = pickle.loads(pickle.dumps(mine, protocol))
    print('own bytearray', protocol, type(back).__name__, bytes(back), back.tag)
del bytearray

# A builtin's method, a nested name in builtins, as CPython writes it (the
# interpreter's builtin methods do not say what they are bound to).
METHOD = {0: '635f5f6275696c74696e5f5f0a676574617474720a70300a28635f5f6275696c74696e5f5f0a6c6f6e670a70310a5666726f6d5f62797465730a70320a7470330a5270340a2e', 1: '635f5f6275696c74696e5f5f0a676574617474720a710028635f5f6275696c74696e5f5f0a6c6f6e670a7101580a00000066726f6d5f627974657371027471035271042e', 2: '8002635f5f6275696c74696e5f5f0a676574617474720a7100635f5f6275696c74696e5f5f0a6c6f6e670a7101580a00000066726f6d5f627974657371028671035271042e', 3: '8003636275696c74696e730a676574617474720a7100636275696c74696e730a696e740a7101580a00000066726f6d5f627974657371028671035271042e', 4: '8004953c000000000000008c086275696c74696e73948c07676574617474729493948c086275696c74696e73948c03696e749493948c0a66726f6d5f627974657394869452942e', 5: '8005953c000000000000008c086275696c74696e73948c07676574617474729493948c086275696c74696e73948c03696e749493948c0a66726f6d5f627974657394869452942e'}
for protocol in range(6):
    back = pickle.loads(bytes.fromhex(METHOD[protocol]))
    print('method', protocol, back(b'\x01\x00', 'big'))

# A later item's hooks see the items before it, at protocol 0 one at a time.
for protocol in range(6):
    owner = [1]
    owner.append(SeesOwner(owner))
    pickle.loads(pickle.dumps(owner, protocol))

# Python 2 names are mapped only for a pickle of protocol 0 to 2.
class Seen(pickle.Unpickler):
    def find_class(self, module, name):
        print('asked for', module, name)
        return super().find_class(module, name)

for protocol in (0, 2, 3, 4):
    try:
        Seen(io.BytesIO(pickle.dumps(len, protocol))).load()
        print('len', protocol, 'loaded')
    except Exception as error:
        print('len', protocol, type(error).__name__)

class Named(pickle.Unpickler):
    def find_class(self, module, name):
        try:
            found = super().find_class(module, name)
            return '%s.%s' % (found.__module__ if hasattr(found, '__module__') else '?', name)
        except Exception as error:
            return type(error).__name__

# GLOBAL 'copy_reg _reconstructor': Python 2's copyreg below protocol 3, a
# module of that name (here none) from protocol 3 on.
for header in (b'', b'\x80\x02', b'\x80\x03'):
    data = header + b'ccopy_reg\n_reconstructor\n.'
    print('copy_reg', header.hex(), Named(io.BytesIO(data)).load())

# An unpickler's find_class before any load maps Python 2 names, as one
# of protocol 0 does.
early = Seen(io.BytesIO(b''))
print('early', early.find_class('__builtin__', 'len') is len)


class Peek:
    def __setstate__(self, state):
        print('peek sees', sorted(state['seen']) if isinstance(state['seen'], dict)
              else len(state['seen']))


def _text(s):
    return b'X' + len(s).to_bytes(4, 'little') + s.encode()


# A Peek whose state holds memo 0, the container being filled.
PEEK = b'c__main__\nPeek\n)\x81}' + _text('seen') + b'h\x00sb'

# Each SETITEM sets its entry before the next value is made; SETITEMS
# makes its whole batch, then sets it.
DICTS = (
    b'}q\x00' + _text('a') + b'K\x01s' + _text('b') + PEEK + b's.',
    b'}q\x00(' + _text('a') + b'K\x01' + _text('b') + PEEK + b'u.',
    b'}q\x00(' + _text('a') + b'K\x01u(' + _text('b') + PEEK + _text('c') + PEEK + b'u.',
)
for data in DICTS:
    back = pickle.loads(b'\x80\x02' + data)
    print('dict back', sorted(back))

# The same for APPEND and APPENDS.
LISTS = (
    b']q\x00K\x01a' + PEEK + b'a.',
    b']q\x00(K\x01' + PEEK + b'e.',
    b']q\x00(K\x01e(' + PEEK + PEEK + b'e.',
)
for data in LISTS:
    back = pickle.loads(b'\x80\x02' + data)
    print('list back', len(back))


class OnlyExtend:
    def __init__(self):
        self.items = []

    def extend(self, items):
        items = list(items)
        print('extend', items)
        self.items.extend(items)

    def __reduce__(self):
        return (type(self), (), None, iter(self.items))


class Both(OnlyExtend):
    def append(self, item):
        print('append', item)
        self.items.append(item)


class OnlyAppend:
    def __init__(self):
        self.items = []

    def append(self, item):
        print('append', item)
        self.items.append(item)

    def __reduce__(self):
        return (OnlyAppend, (), None, iter(self.items))


# CPython's unpickler extends by every batch, a single item too, and
# appends only to an object without extend.
for cls in (OnlyExtend, Both, OnlyAppend):
    for count in (1, 2):
        for protocol in (0, 2, 5):
            value = cls()
            value.items = list(range(count))
            print(cls.__name__, count, protocol)
            back = pickle.loads(pickle.dumps(value, protocol))
            print('items', back.items)

# APPEND after APPEND onto an object: an extend each.
back = pickle.loads(b'\x80\x02c__main__\nBoth\n)RK\x01aK\x02a.')
print('appended', back.items)
