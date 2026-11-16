# bytearray: bytes that can change, made, indexed, changed and compared
# as CPython's is, and refusing what it refuses.
import array
import base64
import copy
import io
import json
import operator
import pickle
import re
import struct


def attempt(name, f):
    try:
        print(name, repr(f()))
    except Exception as e:
        print(name, type(e).__name__, e)


class Indexed:
    def __init__(self, n=3):
        self.n = n

    def __index__(self):
        return self.n


class NoWhole:
    def __index__(self):
        return 'x'


class Raises:
    def __index__(self):
        raise ValueError('mine')


class RaisesType:
    def __index__(self):
        raise TypeError('mine')


class Kept(int):
    def __int__(self):
        return 0

    def __index__(self):
        return 0


class Over(bytearray):
    def __len__(self):
        return 0

    def __getitem__(self, index):
        return 'mine'

    def __iter__(self):
        return iter([1])


class S(str):
    pass


class Sub(bytearray):
    pass


class B(bytes):
    pass


class WithBytes:
    def __bytes__(self):
        return b'wb'


# Made.
attempt('none', lambda: bytearray())
attempt('text', lambda: bytearray('h\xe9', 'utf-8'))
attempt('text errors', lambda: bytearray('h\xe9', 'ascii', 'replace'))
attempt('text kw', lambda: bytearray('hi', encoding='ascii', errors='strict'))
attempt('text alone', lambda: bytearray('hi'))
attempt('text errors alone', lambda: bytearray('hi', errors='strict'))
attempt('bytes encoding', lambda: bytearray(b'hi', 'ascii'))
attempt('bytes errors', lambda: bytearray(b'hi', errors='strict'))
attempt('int encoding', lambda: bytearray(3, 'ascii'))
attempt('encoding alone', lambda: bytearray(encoding='ascii'))
attempt('count', lambda: (bytearray(3), bytearray(0), bytearray(True), bytearray(Indexed())))
attempt('negative', lambda: bytearray(-1))
attempt('values', lambda: (bytearray([104, 105]), bytearray((1, 2)), bytearray(range(3)), bytearray(n for n in (7, 8)), bytearray({5}), bytearray([True, Indexed()])))
attempt('buffers', lambda: (bytearray(b'ab'), bytearray(bytearray(b'cd')), bytearray(memoryview(b'ef')), bytearray(memoryview(b'abcd')[::2]), bytearray(B(b'gh')), bytearray(array.array('B', [1, 2]))))
attempt('source kw', lambda: bytearray(source=b'ab'))
attempt('three', lambda: bytearray('a', 'ascii', 'strict', 1))
attempt('fromhex', lambda: (bytearray.fromhex('6162 63'), Sub.fromhex('61'), type(Sub.fromhex('61')).__name__))
attempt('fromhex bad', lambda: bytearray.fromhex('6g'))
# bytes() of the same.
attempt('bytes count', lambda: (bytes(3), bytes(True), bytes(Indexed()), bytes()))
attempt('bytes negative', lambda: bytes(-1))
attempt('bytes values', lambda: (bytes([104, 105]), bytes((1, 2)), bytes(range(3)), bytes(n for n in (7, 8)), bytes([True, Indexed()])))
for bad in (None, 2.5, ['a'], [1.0], [256], [-1], [None], object(), len, 'ab'):
    attempt('bytes %s' % type(bad).__name__, lambda: bytes(bad))
    attempt('bytearray %s' % type(bad).__name__, lambda: bytearray(bad))
def raising():
    yield 1
    raise TypeError("'generator' object is not iterable")
attempt('bytes raising', lambda: bytes(raising()))
attempt('bytes text', lambda: (bytes('h\xe9', 'utf-8'), bytes('hi', encoding='ascii'), bytes('h\xe9', 'ascii', 'ignore')))
attempt('bytes encoding alone', lambda: bytes(b'hi', 'ascii'))
attempt('bytes errors alone', lambda: bytes(b'hi', errors='strict'))
# Indexed and sliced.
b = bytearray(b'abcdef')
attempt('get', lambda: (b[0], b[-1], b[Indexed()], b[True], b[1:3], b[::2], b[::-1], b[4:1:-1], b[10:], type(b[1:3]).__name__))
attempt('get out', lambda: b[6])
attempt('get out', lambda: b[-7])
attempt('get key', lambda: b['a'])
attempt('get float', lambda: b[1.0])
attempt('get none', lambda: b[None])
def sets():
    c = bytearray(b'abcdef')
    c[0] = 65; c[-1] = 70; c[Indexed()] = 68
    c[1:3] = b'XY'; c[1:2] = bytearray(b'12'); c[5:] = [33, 34]; c[0:0] = memoryview(b'<'); c[::4] = b'..'
    return c
attempt('set', sets)
attempt('set out', lambda: b.__setitem__(6, 1))
attempt('set big', lambda: b.__setitem__(0, 256))
attempt('set negative', lambda: b.__setitem__(0, -1))
attempt('set str', lambda: b.__setitem__(0, 'a'))
attempt('set bytes', lambda: b.__setitem__(0, b'a'))
attempt('set float', lambda: b.__setitem__(0, 1.5))
attempt('set key', lambda: b.__setitem__('a', 1))
attempt('set extended', lambda: b.__setitem__(slice(0, 6, 2), b'xy'))
attempt('set slice str', lambda: b.__setitem__(slice(0, 1), 'a'))
attempt('set slice int', lambda: b.__setitem__(slice(0, 1), 5))
attempt('set slice values', lambda: b.__setitem__(slice(0, 1), [300]))
def deletes():
    c = bytearray(b'abcdef')
    del c[0]; del c[-1]; del c[1:3]; del c[::2]
    return c
attempt('del', deletes)
attempt('del out', lambda: b.__delitem__(6))
attempt('del key', lambda: b.__delitem__('a'))
# Its own methods.
def methods():
    c = bytearray(b'ab')
    c.append(99); c.append(Indexed()); c.extend(b'de'); c.extend([102, 103]); c.extend(bytearray(b'h')); c.extend(memoryview(b'i')); c.extend(n for n in (106,)); c.extend(array.array('B', [107]))
    c.insert(0, 60); c.insert(100, 62); c.insert(-1, 61)
    out = [bytes(c), c.pop(), c.pop(0), c.pop(-2), bytes(c)]
    c.remove(97); c.reverse()
    d = c.copy(); d.clear()
    c *= 2
    return out + [c, d, c * 0, 2 * bytearray(b'ab'), bytearray(b'ab') * Indexed(), len(c), list(bytearray(b'ab')), bytes(reversed(bytearray(b'ab')))]
attempt('methods', methods)
attempt('append str', lambda: bytearray().append('a'))
attempt('append big', lambda: bytearray().append(256))
attempt('append bytes', lambda: bytearray().append(b'a'))
attempt('insert str', lambda: bytearray().insert(0, 'a'))
attempt('pop empty', lambda: bytearray().pop())
attempt('pop out', lambda: bytearray(b'a').pop(5))
attempt('remove missing', lambda: bytearray(b'a').remove(98))
attempt('remove big', lambda: bytearray(b'a').remove(256))
attempt('remove str', lambda: bytearray(b'a').remove('a'))
attempt('mul str', lambda: bytearray(b'a') * 'b')
attempt('mul float', lambda: bytearray(b'a') * 1.5)
attempt('mul negative', lambda: bytearray(b'a') * -1)
attempt('hash', lambda: hash(bytearray(b'a')))
attempt('repr', lambda: (repr(bytearray(b'a\x00\'"')), str(bytearray(b'a')), repr(Sub(b'a')), str(Sub(b'a')), repr(bytearray())))
attempt('bool', lambda: (bool(bytearray()), bool(bytearray(1)), not bytearray()))
# Compared.
attempt('eq', lambda: (bytearray(b'a') == b'a', b'a' == bytearray(b'a'), bytearray(b'a') == bytearray(b'a'), bytearray(b'a') != b'b', bytearray(b'a') == memoryview(b'a'), bytearray(b'ac') == memoryview(b'abc')[::2], bytearray(b'a') == 'a', bytearray(b'a') == [97], bytearray(b'a') != None, bytearray(b'a') == B(b'a'), Sub(b'a') == bytearray(b'a')))
attempt('order', lambda: (bytearray(b'a') < b'b', bytearray(b'b') <= bytearray(b'b'), bytearray(b'b') > memoryview(b'a'), bytearray(b'a') >= B(b'b'), b'a' < bytearray(b'b'), sorted([bytearray(b'b'), bytearray(b'a')])))
attempt('order int', lambda: bytearray(b'a') < 5)
attempt('order str', lambda: bytearray(b'a') >= 'a')
attempt('order list', lambda: [97] > bytearray(b'a'))
attempt('order strided', lambda: bytearray(b'a') < memoryview(b'abc')[::2])
# What bytes do, as a bytearray.
c = bytearray(b' xAbcabcx ')
attempt('as bytes', lambda: (c.strip(), c.upper(), c.split(), c.find(b'bc'), c.count(bytearray(b'c')), c.replace(b'bc', bytearray(b'-')), c.partition(b'A'), c.startswith(b' x'), c.decode(), c.hex(), c.hex(':', 4), c.center(14, b'*'), c.title(), c.isalpha(), c.join([b'1', bytearray(b'2')]), c.strip().removeprefix(b'x'), c.zfill(12), c.splitlines(), c.translate(None, b' x'), c.lstrip(bytearray(b' x')), c.rsplit(b'c', 1), c.endswith((b'x ', bytearray(b'q'))), c.index(120), c.swapcase() if hasattr(bytes, 'swapcase') else None))
attempt('types', lambda: [type(x).__name__ for x in (c.strip(), c.split()[0], c.partition(b'A')[1], c.join([b'1']), c + b'x', c[:1], c.copy(), c * 2, bytes(c), c.decode(), c.hex())])
attempt('missing', lambda: c.nothing)
attempt('format', lambda: ('%s' % bytearray(b'a'), '{}'.format(bytearray(b'a')), '{!r:>16}'.format(bytearray(b'a')), b'%s' % bytearray(b'a'), b'%b|%c' % (bytearray(b'ab'), bytearray(b'c'))))
attempt('isinstance', lambda: (isinstance(c, bytearray), isinstance(c, bytes), isinstance(Sub(), bytearray), issubclass(Sub, bytearray), type(c) is bytearray, bytearray.__name__))
attempt('iter', lambda: (list(c[:3]), [x for x in c[1:3]], max(c), min(c), sum(c[:2]), 120 in c, 300 in c if False else None, b'bc' in c, bytearray(b'cx') in c, memoryview(b'Ab') in c, B(b' x') in c))
attempt('in big', lambda: 256 in c)
attempt('in str', lambda: 'a' in c)
attempt('in none', lambda: None in c)
attempt('in strided', lambda: memoryview(b'xAx')[::2] in c)
attempt('in index', lambda: Indexed() in bytearray(b'\x03'))

# What it takes after it, in it and as what it is made of, and what it
# refuses, next to what bytes do with the same.
for value in (5, 'ab', [1, 2], (3, 4), None, 2.5, b'yz', bytearray(b'q'), memoryview(b'mv'), B(b'sub'), WithBytes(), Indexed(), {1: 2}, {9}, [256], [-1], ['a'], [1.0], True):
    name = type(value).__name__
    attempt('add %s' % name, lambda: bytearray(b'x') + value)
    attempt('radd %s' % name, lambda: value + bytearray(b'x'))
    attempt('bytes add %s' % name, lambda: b'x' + value)
    attempt('iadd %s' % name, lambda: bytearray(b'x').__iadd__(value))
    def extend():
        b = bytearray(b'x')
        b.extend(value)
        return b
    attempt('extend %s' % name, extend)
    def setslice():
        b = bytearray(b'xyz')
        b[1:2] = value
        return b
    attempt('setslice %s' % name, setslice)
    attempt('make %s' % name, lambda: bytearray(value))
    attempt('bytes %s' % name, lambda: bytes(value))
    attempt('eq %s' % name, lambda: (bytearray(b'\x01\x02') == value, value == bytearray(b'\x01\x02')))
    attempt('in %s' % name, lambda: value in bytearray(b'ab\x05'))
    attempt('join %s' % name, lambda: bytearray(b'-').join([value]))
    attempt('bjoin %s' % name, lambda: b'-'.join([value, value]))

# bytes.fromhex says where what is no hexadecimal digit is, and the
# methods of case that bytes have of their own.
for text in ('6162', '61 62', ' 61\t62\n', '6g', 'g6', '616', '61 6', '6 1', '', '  ', '61  62', 'é1', '61é', 'zz', '6162 6'):
    attempt('fromhex %r' % text, lambda: bytes.fromhex(text))
attempt('fromhex bytes', lambda: bytes.fromhex(b'61'))
attempt('fromhex int', lambda: bytes.fromhex(5))
for b in (b'hello world', b'HELLO', b'hELLO wORLD', b"they're bill's", b'', b'123', b'a1b2', b'Hello World', b'A', b'a', b'\xe9cole \xc9', b'1a', b'A1a'):
    attempt('case %r' % b, lambda: (b.capitalize(), b.title(), b.swapcase(), b.islower(), b.isupper(), b.istitle()))

# Indexed, set and searched by whole numbers of any kind, and read past
# what a class deriving from it says of itself.
b = bytearray(b'abcdef')
attempt('kept get', lambda: (b[Kept(1)], b[Kept(-1)], b[Kept(1):Kept(3)], b[Indexed(1):Indexed(4):Indexed(2)], b[:Indexed(2)]))
attempt('get slice text', lambda: b['a':])
attempt('get slice no whole', lambda: b[NoWhole():])
attempt('get no whole', lambda: b[NoWhole()])


def kept_set():
    c = bytearray(b'abcdef')
    c[Kept(0)] = Kept(65)
    c[Indexed(1):Indexed(2)] = b'XY'
    c[Kept(4):] = [Kept(48), Indexed(49)]
    del c[Indexed(0)]
    del c[Kept(0):Indexed(1)]
    c.append(Kept(50))
    c.insert(Indexed(1), Kept(51))
    c.insert(Kept(0), 52)
    c.extend([Kept(53)])
    return c, c.pop(Indexed(1)), c.pop(Kept(0)), c * Kept(2), Kept(2) * c[:1], bytearray(Kept(2)), Kept(53) in c, c.count(Kept(53)), c.find(Indexed(53)), c.index(Kept(53)), c.remove(Kept(53)), c


attempt('kept set', kept_set)
attempt('set no whole', lambda: b.__setitem__(0, NoWhole()))
attempt('set slice text', lambda: b.__setitem__(slice('a', None), b'x'))
attempt('del slice text', lambda: b.__delitem__(slice('a', None)))
attempt('pop text', lambda: bytearray(b'a').pop('a'))
attempt('pop none', lambda: bytearray(b'a').pop(None))
attempt('pop float', lambda: bytearray(b'a').pop(0.0))
attempt('insert text', lambda: bytearray(b'a').insert('a', 1))
attempt('insert none', lambda: bytearray(b'a').insert(None, 1))
attempt('insert far', lambda: (lambda c: (c.insert(-100, 49), c.insert(100, 50), c)[2])(bytearray(b'a')))
attempt('mul no whole', lambda: bytearray(b'a') * NoWhole())
attempt('imul', lambda: (lambda c: (c.__imul__(Indexed(2)), c.__imul__(0), c))(bytearray(b'ab')))
attempt('count no whole', lambda: bytearray(NoWhole()))
attempt('find index', lambda: (b'abc'.find(Indexed(98)), b'abc'.count(Kept(98)), b'abc'.index(Indexed(99)), b'abc'.rfind(True)))
attempt('find index big', lambda: b'abc'.find(Indexed(256)))
attempt('find no whole', lambda: b'abc'.find(NoWhole()))
attempt('find float', lambda: b'abc'.find(98.0))

# Read past what a class deriving from it says.
s = Over(b'abc')
attempt('sub', lambda: (len(s), s[0], list(s), bytes(s), bytearray(s), s + b'd', b'z' + s, s == b'abc', b'abc' == s, s.upper(), s.find(b'c'), s.hex(), s.decode(), bytes(memoryview(s)), b'-'.join([s]), s.copy(), s * 2, s < b'abd', b'b' in s, 98 in s, repr(s)))
attempt('sub types', lambda: [type(x).__name__ for x in (s + b'd', s.copy(), s * 2, s.upper(), s.strip(), bytearray.__getitem__(s, slice(0, 1)), s.__iadd__(b''), s.__imul__(1), Over.fromhex('61'), s.split()[0], s.partition(b'b')[0], s.join([b'a']), s.replace(b'a', b'b'), s.center(5), s.translate(None))])



attempt('reversed', lambda: (list(reversed(bytearray(b'abc'))), sorted(bytearray(b'cab')), tuple(bytearray(b'ab')), set(bytearray(b'aa')), list(enumerate(bytearray(b'ab'))), dict(zip(bytearray(b'ab'), 'xy'))))

# Copied and kept.
attempt('copy', lambda: (lambda c: (copy.copy(c), copy.deepcopy(c), copy.copy(c) is c, copy.copy(c) == c, type(copy.copy(Over(b'a'))).__name__))(bytearray(b'ab')))
for protocol in range(0, 6):
    attempt('pickle %d' % protocol, lambda: (pickle.loads(pickle.dumps(bytearray(b'a\xffb'), protocol)), type(pickle.loads(pickle.dumps(bytearray(b'ab'), protocol))).__name__))
attempt('pickle in list', lambda: pickle.loads(pickle.dumps([bytearray(b'ab'), b'cd'])))

# Filled by what reads into it.
def filled():
    c = bytearray(4)
    n = io.BytesIO(b'abcdef').readinto(c)
    return n, c


attempt('readinto', filled)


def packed():
    c = bytearray(6)
    struct.pack_into('<HB', c, 1, 0x4142, 67)
    return c, struct.unpack_from('<HB', c, 1), struct.unpack('<3H', c), struct.calcsize('<HB')


attempt('pack_into', packed)
attempt('pack_into short', lambda: struct.pack_into('<I', bytearray(2), 0, 1))
attempt('pack_into bytes', lambda: struct.pack_into('<B', b'ab', 0, 1))
attempt('json', lambda: (json.loads(bytearray(b'[1, "a"]')), json.loads(b'{"a": 1}')))
attempt('base64', lambda: (base64.b64encode(bytearray(b'ab')), base64.b64decode(bytearray(b'YWI=')), base64.b16encode(bytearray(b'a'))))
attempt('re', lambda: (re.match(b'a+', bytearray(b'aab')).group(), re.sub(b'a', b'x', bytearray(b'aba')), re.findall(b'.', bytearray(b'ab')), re.split(b'b', bytearray(b'abc'))))
attempt('str', lambda: (str(bytearray(b'ab'), 'ascii'), str(bytearray(b'ab')), bytearray(b'h\xc3\xa9').decode(), bytearray(b'\xff').decode('utf-8', 'replace'), bytearray(b'ab').decode(errors='ignore'), int(bytearray(b'12')), float(bytearray(b'1.5'))))
attempt('operator', lambda: (operator.getitem(bytearray(b'ab'), 1), operator.contains(bytearray(b'ab'), 97), operator.concat(bytearray(b'a'), b'b'), operator.length_hint(bytearray(b'ab')), operator.index(bytearray(b'ab')[0])))
attempt('slices', lambda: (lambda c: (c.__setitem__(slice(None), b''), c, c.__setitem__(slice(len(c), None), b'xy'), c, c.__delitem__(slice(None)), c, c.__setitem__(slice(5, 9), b'q'), c, c.__setitem__(slice(0, 0), bytearray(b'<')), c)[1::2])(bytearray(b'abc')))
attempt('self', lambda: (lambda c: (c.extend(c), c.__iadd__(c), c.__setitem__(slice(1, 2), c), c)[-1])(bytearray(b'ab')))
attempt('methods kw', lambda: (bytearray(b'a b').split(maxsplit=1), bytearray(b'a\nb').splitlines(keepends=True), bytearray(b'a\tb').expandtabs(4), bytearray(b'a b').split(sep=None), bytearray(b'aXb').split(b'X', maxsplit=1), bytearray(b'abc').hex(sep=':'), bytearray(b'ab').decode(encoding='ascii')))

# Sliced going down, and by bounds asked which numbers they are in
# CPython's order.
class Counter:
    def __init__(self, n=0):
        self.n = n

    def __index__(self):
        self.n += 1
        return self.n


def changed(change):
    c = bytearray(b'abcdef')
    change(c)
    return c


b = bytearray(b'abcdef')
attempt('down', lambda: (b[::-1], b[::-2], b[4:1:-1], b[-10::-1], b[10::-1], b[:10:-1], b[2::-1], b[:-10:-1], b[Indexed(4)::Indexed(-2)], bytearray()[::-1]))
attempt('set down', lambda: (changed(lambda c: c.__setitem__(slice(None, None, -1), b'123456')), changed(lambda c: c.__setitem__(slice(None, None, -2), b'123')), changed(lambda c: c.__setitem__(slice(4, 1, -1), b'xyz')), changed(lambda c: c.__setitem__(slice(-10, None, -1), b'')), changed(lambda c: c.__setitem__(slice(1, 4, 1), b'')), changed(lambda c: c.__setitem__(slice(4, 1), b'XY')), changed(lambda c: c.__setitem__(slice(1, 4, None), b'Z'))))
attempt('set down short', lambda: changed(lambda c: c.__setitem__(slice(None, None, -1), b'12')))
attempt('set down nothing', lambda: changed(lambda c: c.__setitem__(slice(-10, None, -1), b'1')))
attempt('del down', lambda: (changed(lambda c: c.__delitem__(slice(None, None, -1))), changed(lambda c: c.__delitem__(slice(None, None, -2))), changed(lambda c: c.__delitem__(slice(4, 1, -1))), changed(lambda c: c.__delitem__(slice(-10, None, -1))), changed(lambda c: c.__delitem__(slice(10, None))), changed(lambda c: c.__delitem__(slice(4, 1)))))
c = Counter()
attempt('order', lambda: (bytearray(b'abcdefghi')[c:c:c], c.n))
c = Counter()
attempt('order del', lambda: (changed(lambda d: d.__delitem__(slice(c, None, c))), c.n))
attempt('zero step', lambda: b[::0])
attempt('zero step set', lambda: b.__setitem__(slice(None, None, 0), b''))
attempt('zero step del', lambda: b.__delitem__(slice(None, None, 0)))
attempt('set step one', lambda: (changed(lambda c: c.__setitem__(slice(0, 2, 1), b'12345')), changed(lambda c: c.__setitem__(slice(0, 2, Indexed(1)), b'')), changed(lambda c: c.__setitem__(slice(None, None, True), b'q'))))

# What cannot say which number it is is made of its values, if it has
# any, and `%` is that of bytes.
attempt('bytes no whole', lambda: bytes(NoWhole()))
attempt('bytes raises', lambda: bytes(Raises()))
attempt('bytes raises type', lambda: bytes(RaisesType()))
attempt('bytearray no whole', lambda: bytearray(NoWhole()))
attempt('bytearray raises', lambda: bytearray(Raises()))
attempt('bytearray raises type', lambda: bytearray(RaisesType()))
attempt('bytes [no whole]', lambda: bytes([NoWhole()]))
attempt('bytes [raises]', lambda: bytes([Raises()]))
attempt('bytes [raises type]', lambda: bytes([RaisesType()]))
attempt('from_bytes no whole', lambda: int.from_bytes(NoWhole(), 'big'))
attempt('mod', lambda: (bytearray(b'%d-%s') % (5, b'x'), type(bytearray(b'%d') % 5).__name__, b'%s' % bytearray(b'a')))

# Pickled as CPython pickles one, byte for byte, and copied.
for protocol in range(0, 6):
    attempt('dumps %d' % protocol, lambda: (pickle.dumps(bytearray(b'a\xffb'), protocol), pickle.dumps(bytearray(), protocol)))
    attempt('dumps sub %d' % protocol, lambda: pickle.loads(pickle.dumps(Sub(b'ab'), protocol)))


def kept():
    s = Sub(b'ab')
    s.tag = 'kept'
    t = pickle.loads(pickle.dumps(s))
    u = copy.deepcopy(s)
    return type(t).__name__, t, t.tag, u, u.tag, copy.copy(s).tag, s.__reduce_ex__(2)[1:], s.__reduce_ex__(4)[1:], bytearray(b'a').__reduce_ex__(3)[1:], bytearray(b'\xff').__reduce_ex__(0)[1:]


attempt('kept', kept)
attempt('re', lambda: (re.match(b'a+', bytearray(b'aab')).group(), re.sub(b'a', b'x', bytearray(b'aba')), re.findall(b'.', bytearray(b'ab')), re.split(b'b', bytearray(b'abc')), re.search(b'b', memoryview(b'abc')).span(), re.sub(b'a', bytearray(b'x'), b'aba'), re.sub(b'(a)', bytearray(b'<\\1>'), bytearray(b'aba')), re.sub('a', S('x'), 'aba'), re.fullmatch(b'abc', bytearray(b'abc')) is not None))
attempt('re types', lambda: [type(x).__name__ for x in (re.match(b'a', bytearray(b'a')).group(), re.sub(b'a', b'x', bytearray(b'a')), re.findall(b'a', bytearray(b'a'))[0], re.split(b'b', bytearray(b'abc'))[0])])
attempt('re mixed', lambda: re.match('a', bytearray(b'a')))
attempt('re strided', lambda: re.match(b'a', memoryview(b'abc')[::2]))
attempt('re none', lambda: re.match(b'a', None))
attempt('re int', lambda: re.match(b'a', 5))

# The order things are asked in: an index before the byte, a slice's bounds
# before the value; and what a view that steps over bytes may be given to.
strided = memoryview(b'abcd')[::2]
attempt('extend strided', lambda: changed(lambda c: c.extend(strided)))
attempt('iadd strided', lambda: changed(lambda c: c.__iadd__(strided)))
attempt('add strided', lambda: bytearray(b'x') + strided)
attempt('set strided', lambda: changed(lambda c: c.__setitem__(slice(0, 1), strided)))
attempt('made strided', lambda: bytearray(strided))
attempt('join strided', lambda: bytearray(b'-').join([strided]))
attempt('in no whole', lambda: NoWhole() in bytearray(b'abc'))
attempt('in raises', lambda: Raises() in bytearray(b'abc'))
attempt('bytes in raises', lambda: Raises() in b'abc')
attempt('set order', lambda: bytearray(b'abc').__setitem__(slice('a', None), 5))
attempt('set order text', lambda: bytearray(b'abc').__setitem__(slice('a', None), 'x'))
attempt('set order values', lambda: bytearray(b'abc').__setitem__(slice('a', None), [300]))
attempt('set zero step values', lambda: bytearray(b'abc').__setitem__(slice(None, None, 0), [300]))
attempt('set index order', lambda: bytearray(b'abc').__setitem__('a', 'x'))
attempt('set index out order', lambda: bytearray(b'abc').__setitem__(9, 'x'))
attempt('set index out big', lambda: bytearray(b'abc').__setitem__(9, 300))
attempt('insert order', lambda: bytearray(b'abc').insert('a', 'x'))
attempt('pop order', lambda: bytearray().pop('a'))
attempt('array', lambda: (bytearray(b'x') + array.array('B', [65]), bytearray(array.array('H', [1])), changed(lambda c: c.extend(array.array('B', [66]))), bytearray(b'A') == array.array('B', [65]), array.array('B', [65]) in bytearray(b'A')))
attempt('remove no whole', lambda: bytearray(b'a').remove(NoWhole()))
attempt('count no whole', lambda: bytearray(b'a').count(NoWhole()))
attempt('append raises', lambda: bytearray(b'a').append(Raises()))
attempt('mul raises', lambda: bytearray(b'a') * Raises())
attempt('get raises', lambda: bytearray(b'a')[Raises()])


# Each index, count and byte is asked for once, and what a number may
# not be is said as CPython says it.
class Both(int):
    def __index__(self):
        return 1

    def __int__(self):
        return 2


class Neg:
    def __index__(self):
        return -1


def partial():
    d = bytearray(b'a')
    try:
        d.extend([66, 300, 67])
    except ValueError as e:
        return d, str(e)


c = Counter()
attempt('get once', lambda: (bytearray(b'abcdef')[c], c.n))
c = Counter()
attempt('set once', lambda: (changed(lambda d: d.__setitem__(c, c)), c.n))
c = Counter()
attempt('del once', lambda: (changed(lambda d: d.__delitem__(c)), c.n))
c = Counter()
attempt('insert once', lambda: (changed(lambda d: d.insert(c, c)), c.n))
c = Counter()
attempt('pop once', lambda: (changed(lambda d: d.pop(c)), c.n))
c = Counter(96)
attempt('append once', lambda: (changed(lambda d: d.append(c)), c.n))
c = Counter(96)
attempt('remove once', lambda: (changed(lambda d: d.remove(c)), c.n))
c = Counter(96)
attempt('in once', lambda: (c in bytearray(b'abc'), c.n))
c = Counter(96)
attempt('count once', lambda: (bytearray(b'abca').count(c), c.n))
c = Counter(96)
attempt('find once', lambda: (bytearray(b'abca').find(c), c.n))
c = Counter(96)
attempt('index once', lambda: (bytearray(b'abca').index(c), c.n))
c = Counter()
attempt('mul once', lambda: (bytearray(b'ab') * c, c.n))
c = Counter()
attempt('rmul once', lambda: (c * bytearray(b'ab'), c.n))
c = Counter()
attempt('imul once', lambda: (changed(lambda d: d.__imul__(c)), c.n))
c = Counter()
attempt('made once', lambda: (bytearray(c), c.n))
c = Counter(64)
attempt('made list once', lambda: (bytearray([c, c]), c.n))
c = Counter(64)
attempt('extend once', lambda: (changed(lambda d: d.extend([c, c])), c.n))
c = Counter(64)
attempt('set slice once', lambda: (changed(lambda d: d.__setitem__(slice(0, 1), [c, c])), c.n))
attempt('kept', lambda: (bytearray(b'abc')[Both(2)], bytearray(Both(3)), bytearray([Both(70)]), bytearray(b'ab') * Both(2), Both(98) in bytearray(b'abc'), bytearray(b'abc').count(Both(98))))
attempt('neg mul', lambda: (bytearray(b'ab') * Neg(), bytearray(b'ab') * -3, bytearray(b'ab') * 0))
attempt('neg made', lambda: bytearray(Neg()))
attempt('neg made int', lambda: bytearray(-1))
attempt('neg in', lambda: Neg() in bytearray(b'a'))
attempt('big in', lambda: 256 in bytearray(b'a'))
attempt('neg pop', lambda: (changed(lambda d: d.pop(Neg())), changed(lambda d: d.pop(-6))))
attempt('pop out', lambda: bytearray(b'abc').pop(3))
attempt('pop out neg', lambda: bytearray(b'abc').pop(-4))
attempt('pop empty', lambda: bytearray().pop())
attempt('pop empty at', lambda: bytearray().pop(5))
attempt('insert far', lambda: (changed(lambda d: d.insert(100, 65)), changed(lambda d: d.insert(-100, 65)), changed(lambda d: d.insert(-1, 65))))
attempt('insert big', lambda: bytearray(b'a').insert(0, 256))
attempt('insert neg', lambda: bytearray(b'a').insert(0, -1))
attempt('remove missing', lambda: bytearray(b'a').remove(98))
attempt('remove big', lambda: bytearray(b'a').remove(256))
attempt('remove text', lambda: bytearray(b'a').remove('a'))
attempt('remove bytes', lambda: bytearray(b'a').remove(b'a'))
attempt('append text', lambda: bytearray(b'a').append('a'))
attempt('append bytes', lambda: bytearray(b'a').append(b'a'))
attempt('append float', lambda: bytearray(b'a').append(1.0))
attempt('extend text', lambda: bytearray(b'a').extend('a'))
attempt('extend int', lambda: bytearray(b'a').extend(5))
attempt('extend none', lambda: bytearray(b'a').extend(None))
attempt('extend big', lambda: bytearray(b'a').extend([1, 256]))
attempt('extend partial', lambda: partial())
attempt('extend gen', lambda: changed(lambda d: d.extend(x for x in (65, 66))))
attempt('extend self', lambda: changed(lambda d: d.extend(d)))
attempt('set self', lambda: changed(lambda d: d.__setitem__(slice(0, 2), d)))
attempt('set self stepped', lambda: changed(lambda d: d.__setitem__(slice(None, None, -1), d)))
attempt('iadd text', lambda: bytearray(b'a').__iadd__('a'))
attempt('iadd list', lambda: bytearray(b'a').__iadd__([1]))
attempt('add list', lambda: bytearray(b'a') + [1])
attempt('radd', lambda: (b'a' + bytearray(b'b'), type(b'a' + bytearray(b'b')).__name__, type(bytearray(b'a') + b'b').__name__))
attempt('radd list', lambda: [1] + bytearray(b'a'))
attempt('radd text', lambda: 'a' + bytearray(b'a'))
attempt('radd view', lambda: memoryview(b'a') + bytearray(b'a'))
attempt('mul float', lambda: bytearray(b'a') * 1.5)
attempt('mul text', lambda: bytearray(b'a') * 'a')
attempt('mul self', lambda: bytearray(b'a') * bytearray(b'a'))
attempt('compare', lambda: (bytearray(b'a') < b'b', bytearray(b'a') < bytearray(b'b'), b'a' < bytearray(b'b'), bytearray(b'a') <= memoryview(b'a'), bytearray(b'b') > array.array('B', [97]), bytearray(b'a') == 'a', bytearray(b'a') != 'a', bytearray(b'a') == 97, bytearray() == [], bytearray(b'a') == memoryview(b'a'), memoryview(b'a') == bytearray(b'a')))
attempt('compare text', lambda: bytearray(b'a') < 'a')
attempt('compare int', lambda: bytearray(b'a') < 5)
attempt('compare list', lambda: bytearray(b'a') >= [97])
attempt('compare none', lambda: bytearray(b'a') > None)
attempt('hash', lambda: hash(bytearray(b'a')))
attempt('dict key', lambda: {bytearray(b'a'): 1})
attempt('set member', lambda: bytearray(b'a') in {b'a'})
attempt('bool', lambda: (bool(bytearray()), bool(bytearray(b'\0')), not bytearray()))
attempt('len', lambda: (len(bytearray(5)), len(bytearray()), len(bytearray(b'ab') * 3)))
attempt('iter', lambda: (list(bytearray(b'ab')), list(reversed(bytearray(b'ab'))), sorted(bytearray(b'ba')), max(bytearray(b'ab')), sum(bytearray(b'ab')), tuple(bytearray(b'ab')), set(bytearray(b'aa')), list(enumerate(bytearray(b'ab'))), [x for x in bytearray(b'ab')], bytes(bytearray(b'ab')), b''.join([bytearray(b'a'), b'b']), bytearray(b'-').join([b'a', bytearray(b'b')])))
attempt('join type', lambda: (type(bytearray(b'-').join([b'a'])).__name__, type(b'-'.join([bytearray(b'a')])).__name__))
attempt('join text', lambda: bytearray(b'-').join(['a']))
attempt('join int', lambda: bytearray(b'-').join([1]))
attempt('join self', lambda: bytearray(b'-').join(bytearray(b'ab')))
attempt('str', lambda: (str(bytearray(b'a\n\xff"\'')), repr(bytearray()), '%s' % bytearray(b'a'), '%r' % bytearray(b'a'), '{}'.format(bytearray(b'a')), f'{bytearray(b"a")!r}', ascii(bytearray(b'\xff'))))
attempt('format spec', lambda: format(bytearray(b'a'), '>5'))
attempt('decode', lambda: (bytearray(b'a\xc3\xa9').decode(), bytearray(b'a\xe9').decode('latin-1'), bytearray(b'\xff').decode('utf-8', 'replace'), str(bytearray(b'ab'), 'ascii'), bytearray(b'a').decode(encoding='ascii', errors='strict')))
attempt('decode bad', lambda: bytearray(b'\xff').decode())
attempt('made text', lambda: (bytearray('a\xe9', 'utf-8'), bytearray('ab', 'ascii'), bytearray('a\xe9', 'ascii', 'replace'), bytearray('ab', encoding='utf-16-le'), bytearray(source=b'a'), bytearray(source='a', encoding='ascii')))
attempt('made text bare', lambda: bytearray('a'))
attempt('made enc no text', lambda: bytearray(b'a', 'ascii'))
attempt('made errors only', lambda: bytearray(b'a', errors='strict'))
attempt('made three', lambda: bytearray('a', 'ascii', 'strict', 1))
attempt('made kw', lambda: bytearray(nope=1))
attempt('made float', lambda: bytearray(1.5))
attempt('made none', lambda: bytearray(None))
attempt('made object', lambda: bytearray(object()))
attempt('made big', lambda: bytearray([256]))
attempt('made neg item', lambda: bytearray([-1]))
attempt('made text item', lambda: bytearray(['a']))
attempt('made float item', lambda: bytearray([1.0]))
attempt('made dict', lambda: (bytearray({65: 1}), bytearray(range(3)), bytearray((65, 66)), bytearray({65}), bytearray(iter([65])), bytearray(x for x in [65]), bytearray(bytearray(b'a')), bytearray(memoryview(b'ab')), bytearray(True), bytearray(False)))


# What cannot be decoded is refused with where it is and why.
attempt('bytes', lambda: b'\xff'.decode())
attempt('bytes mid', lambda: b'ab\xc3'.decode())
attempt('bytes cont', lambda: b'a\xc3(b'.decode())
attempt('bytes ascii', lambda: b'a\xff'.decode('ascii'))
attempt('str', lambda: str(b'\xff', 'utf-8'))
attempt('bytearray', lambda: bytearray(b'\xff').decode())
attempt('bytearray ascii', lambda: bytearray(b'a\xff').decode('ascii'))
attempt('view', lambda: str(memoryview(b'\xff'), 'utf-8'))
attempt('cut', lambda: b'ab\xe2\x82'.decode())
attempt('cut four', lambda: b'\xf0\x9f\x98'.decode())
attempt('over', lambda: b'\xc0\x80'.decode())
attempt('surrogate', lambda: b'\xed\xa0\x80'.decode())
attempt('high', lambda: b'\xf5\x80\x80\x80'.decode())
attempt('sig', lambda: b'\xef\xbb\xbfa\xff'.decode('utf-8-sig'))
attempt('ascii replace', lambda: b'a\xff'.decode('ascii', 'replace'))
attempt('lone cont', lambda: b'a\x80'.decode())
attempt('e0 short', lambda: b'\xe0\x80\x80'.decode())
attempt('f4 over', lambda: b'\xf4\x90\x80\x80'.decode())


# What the reviews of the change found: replacements that are called,
# kinds that do not go together, a match that keeps what was searched,
# operators the other side answers, and the state a class says it has.
class CallArray(bytearray):
    def __call__(self, match):
        return b'z'


class CallBytes(bytes):
    def __call__(self, match):
        return b'z'


class CallStr(str):
    def __call__(self, match):
        return 'called'


class Repeat:
    def __rmul__(self, other):
        return ('rmul', other)

    def __mul__(self, other):
        return ('mul', other)

    def __radd__(self, other):
        return ('radd', other)

    def __add__(self, other):
        return ('add', other)

    def __rmod__(self, other):
        return ('rmod', other)

    def __eq__(self, other):
        return 'eq'

    def __lt__(self, other):
        return 'lt'

    def __gt__(self, other):
        return 'gt'


class State(bytearray):
    def __getstate__(self):
        return {'tag': 'serialized'}


class Shaped(bytearray):
    def __getstate__(self):
        return ('shape', 5)

    def __setstate__(self, state):
        self.got = state


class NoState(bytearray):
    def __getstate__(self):
        return None


class Declines:
    def __radd__(self, other):
        return NotImplemented

    def __rmul__(self, other):
        return NotImplemented


class Either:
    def __index__(self):
        return 2

    def __rmul__(self, other):
        return 'rmul first'

    def __mul__(self, other):
        return 'mul first'


class IntBoth(int):
    def __rmul__(self, other):
        return 'int rmul'


class Falsy(bytearray):
    def __getstate__(self):
        return {}


class Slotted(bytearray):
    def __getstate__(self):
        return (None, {'tag': 'slot'})


def state(cls, protocol=None):
    s = cls(b'ab')
    s.tag = 'original'
    t = pickle.loads(pickle.dumps(s, protocol)) if protocol is not None else copy.deepcopy(s)
    return type(t).__name__, t, getattr(t, 'tag', None), getattr(t, 'got', None)


def mutated():
    b = bytearray(b'abc')
    m = re.search(b'a(b)', b)
    b[0] = 122
    b[1] = 121
    return m.string is b, m.group(), m.group(1), m.groups(), m[0], m.span(), m.start(), m.end(), m.expand(b'<\\1>')


def viewed():
    b = bytearray(b'abc')
    v = memoryview(b)
    m = re.search(b'a', v)
    b[0] = 122
    return m.string is v, m.group()


def kept_text():
    m = re.search('a', 'abc')
    n = re.search(b'a', b'abc')
    return m.string, n.string, type(n.string).__name__


def sub_mutated():
    b = bytearray(b'aba')
    return re.sub(b'a', lambda m: bytes(m.string), b), [m.string is b for m in re.finditer(b'a', b)]


def imul_op():
    c = bytearray(b'ab')
    c *= Repeat()
    return c


def iadd_op():
    c = bytearray(b'ab')
    c += Repeat()
    return c


def empty_iadd():
    b = bytearray()
    b += b
    return b


def self_iadd():
    b = bytearray(b'a')
    b += b
    return b


def shrunk():
    b = bytearray(b'xxabc')
    m = re.search(b'(a)(b)(c)', b)
    del b[3:]
    return m.group(), m.groups(), m.span(), m[2], m.groupdict(), m.string is b


def grown():
    b = bytearray(b'abc')
    m = re.search(b'(?P<n>b)', b)
    b[0:0] = b'zz'
    return m.group(), m.group('n'), m.groupdict(), m.start('n'), m.expand(b'[\\g<n>]')


def over_array():
    a = array.array('B', b'abc')
    m = re.search(b'b', a)
    a[1] = 122
    return m.string is a, m.group()


def over_text():
    s = S('abc')
    m = re.search('b', s)
    plain = 'abc'
    n = re.search('b', plain)
    return m.string is s, type(m.string).__name__, n.string is plain, n.string


def over_bytes():
    s = B(b'abc')
    m = re.search(b'b', s)
    return m.string is s, type(m.string).__name__, m.group(), type(m.group()).__name__


def found_all():
    b = bytearray(b'a1a2')
    found = list(re.finditer(b'a(.)', b))
    b[1] = 57
    return [m.group(1) for m in found], re.findall(b'a(.)', b), [m.string is b for m in found]


def full():
    b = bytearray(b'ab')
    return (re.fullmatch(b'ab', b).string is b, re.match(b'a', b).string is b, re.compile(b'a').search(b).string is b, re.compile(b'b').match(b, 1).string is b, re.compile(b'b').fullmatch(b, 1, 2).string is b)


def calls_all():
    seen = []

    def repl(m):
        seen.append(m.group())
        return 5 if len(seen) == 1 else b'x'

    try:
        re.sub(b'a', repl, b'aba')
    except TypeError as e:
        return seen, str(e)


attempt('call array', lambda: re.sub(b'a', CallArray(b'x'), b'aba'))
attempt('call bytes', lambda: re.sub(b'a', CallBytes(b'x'), b'aba'))
attempt('call str', lambda: re.sub('a', CallStr('literal'), 'a'))
attempt('call subn', lambda: re.subn('a', CallStr('literal'), 'aa'))
attempt('call compiled', lambda: re.compile(b'a').sub(CallArray(b'x'), b'aba'))
attempt('mul rmul', lambda: bytearray(b'ab') * Repeat())
attempt('rmul mul', lambda: Repeat() * bytearray(b'ab'))
attempt('add radd', lambda: bytearray(b'ab') + Repeat())
attempt('radd add', lambda: Repeat() + bytearray(b'ab'))
attempt('mod rmod', lambda: bytearray(b'ab') % Repeat())
attempt('imul op', lambda: imul_op())
attempt('iadd op', lambda: iadd_op())
attempt('eq', lambda: (bytearray(b'a') == Repeat(), bytearray(b'a') != Repeat(), bytearray(b'a') < Repeat(), bytearray(b'a') > Repeat(), bytearray(b'a') <= Repeat()))
attempt('mul text', lambda: bytearray(b'a') * 'x')
attempt('text mul', lambda: 'x' * bytearray(b'a'))
attempt('mul none', lambda: bytearray(b'a') * None)
attempt('mul float', lambda: bytearray(b'a') * 1.5)
attempt('mul list', lambda: bytearray(b'a') * [1])
attempt('list mul', lambda: [1] * bytearray(b'a'))
attempt('add text', lambda: bytearray(b'a') + 'x')
attempt('add int', lambda: bytearray(b'a') + 5)
attempt('int add', lambda: 5 + bytearray(b'a'))
attempt('mutated', mutated)
attempt('viewed', viewed)
attempt('kept text', kept_text)
attempt('sub mutated', sub_mutated)
attempt('dup source', lambda: bytearray(b'a', source=b'b'))
attempt('dup encoding', lambda: bytearray('a', 'ascii', encoding='utf-16-le'))
attempt('dup errors', lambda: bytearray('a', 'ascii', 'strict', errors='replace'))
attempt('dup init', lambda: bytearray.__init__(bytearray(), b'a', source=b'b'))
attempt('kw only encoding', lambda: bytearray(encoding='ascii'))
attempt('kw only errors', lambda: bytearray(errors='strict'))
attempt('kw source none', lambda: bytearray(source=None))
attempt('kw unknown', lambda: bytearray(b'a', nope=1))
attempt('kw unknown two', lambda: bytearray(b'a', nope=1, other=2))
attempt('empty iadd self', lambda: empty_iadd())
attempt('iadd self', lambda: self_iadd())
attempt('extend self empty', lambda: changed(lambda c: (c.clear(), c.extend(c))))
attempt('imul self', lambda: changed(lambda c: c.__imul__(2)))
attempt('sub mixed array', lambda: re.sub('a', bytearray(b'x'), 'aba'))
attempt('sub mixed view', lambda: re.sub('a', memoryview(b'x'), 'aba'))
attempt('sub mixed bytes', lambda: re.sub('a', b'x', 'aba'))
attempt('sub mixed text', lambda: re.sub(b'a', 'x', b'aba'))
attempt('sub mixed call', lambda: re.sub('a', lambda m: b'x', 'aba'))
attempt('sub mixed call array', lambda: re.sub(b'a', lambda m: bytearray(b'x'), b'aba'))
attempt('sub mixed call text', lambda: re.sub(b'a', lambda m: 'x', b'aba'))
attempt('sub mixed call none', lambda: re.sub(b'a', lambda m: None, b'aba'))
attempt('sub mixed call int', lambda: re.sub(b'a', lambda m: 5, b'aba'))
attempt('sub mixed nomatch', lambda: re.sub('q', bytearray(b'x'), 'aba'))
attempt('sub int', lambda: re.sub('a', 5, 'aba'))
attempt('sub none', lambda: re.sub('a', None, 'aba'))
attempt('extended empty', lambda: (changed(lambda c: c.__setitem__(slice(None, None, 2), b'')), changed(lambda c: c.__setitem__(slice(None, None, -1), b'')), changed(lambda c: c.__setitem__(slice(1, None, 3), [])), changed(lambda c: c.__setitem__(slice(None, None, 2), bytearray())), changed(lambda c: c.__setitem__(slice(5, 0, -2), ''.encode()))))
attempt('extended empty self', lambda: changed(lambda c: (c.clear(), c.__setitem__(slice(None, None, 2), c))))
attempt('extended one', lambda: changed(lambda c: c.__setitem__(slice(None, None, 2), b'x')))
attempt('extended none of', lambda: changed(lambda c: c.__setitem__(slice(10, None, 2), b'')))
attempt('extended none of one', lambda: changed(lambda c: c.__setitem__(slice(10, None, 2), b'x')))
for protocol in (None, 0, 2, 4, 5):
    attempt('state %s' % protocol, lambda: state(State, protocol))
    attempt('shaped %s' % protocol, lambda: state(Shaped, protocol))
    attempt('no state %s' % protocol, lambda: state(NoState, protocol))
attempt('reduce state', lambda: (State(b'a').__reduce_ex__(2)[1:], Shaped(b'a').__reduce_ex__(4)[1:], NoState(b'a').__reduce_ex__(4)[1:], State(b'a').__reduce__()[1:], bytearray(b'a').__reduce__()[1:], bytearray(b'a').__getstate__()))
attempt('copy state', lambda: (lambda t: (t, t.tag))(copy.copy(State(b'a'))))
attempt('declines add', lambda: bytearray(b'a') + Declines())
attempt('declines mul', lambda: bytearray(b'a') * Declines())
attempt('both mul', lambda: bytearray(b'a') * Either())
attempt('both rmul', lambda: Either() * bytearray(b'a'))
attempt('int both', lambda: bytearray(b'a') * IntBoth(2))
attempt('dup unknown', lambda: bytearray(b'a', source=b'b', nope=1))
attempt('dup both', lambda: bytearray('a', 'ascii', source='b', encoding='utf-8'))
attempt('dup over', lambda: bytearray('a', 'ascii', 'strict', source='b'))
attempt('kw errors dup', lambda: bytearray('a', 'ascii', 'strict', errors='x'))
attempt('kw mixed', lambda: (bytearray('a', encoding='ascii'), bytearray('\xff', 'ascii', errors='replace'), bytearray('a', errors='strict', encoding='ascii')))
attempt('reduce empty', lambda: (Sub(b'').__reduce_ex__(4)[1:], bytearray().__reduce_ex__(2)[1:], bytearray().__reduce_ex__(5)[1:], Sub().__reduce__()[1:], bytearray(b'a').__reduce_ex__(3)[1:]))
for protocol in (None, 2, 5):
    attempt('falsy %s' % protocol, lambda: state(Falsy, protocol))
    attempt('slotted %s' % protocol, lambda: state(Slotted, protocol))
    attempt('sub %s' % protocol, lambda: state(Sub, protocol))
    attempt('empty sub %s' % protocol, lambda: (lambda t: (type(t).__name__, t))(pickle.loads(pickle.dumps(Sub(), protocol)) if protocol is not None else copy.deepcopy(Sub())))
attempt('shrunk', shrunk)
attempt('grown', grown)
attempt('over array', over_array)
attempt('over text', over_text)
attempt('over bytes', over_bytes)
attempt('found all', found_all)
attempt('full', full)
attempt('calls all', calls_all)
attempt('item one', lambda: re.sub('b', b'x', 'aba'))
attempt('item one call', lambda: re.sub('b', lambda m: 5, 'aba'))
attempt('item later', lambda: re.sub('a', lambda m: 'x' if m.start() == 0 else b'y', 'aba'))
attempt('item later none', lambda: re.sub('a', lambda m: None if m.start() == 0 else 5, 'aba'))
attempt('item later prefix', lambda: re.sub('b', lambda m: None if m.start() == 1 else 5, 'abab'))
attempt('item group', lambda: re.sub('(a)', b'<\\1>', 'aba'))
attempt('item group first', lambda: re.sub('(a)', b'\\1>', 'aba'))
attempt('item escape', lambda: re.sub('a', b'\\n', 'aba'))
attempt('item text group', lambda: re.sub(b'(a)', '<\\1>', b'aba'))
attempt('call view', lambda: re.sub(b'a', lambda m: memoryview(b'x'), b'aba'))
attempt('call array', lambda: re.sub(b'a', lambda m: array.array('B', b'x'), b'aba'))
attempt('call sub', lambda: (re.sub('a', lambda m: S('x'), 'aba'), re.sub(b'a', lambda m: B(b'x'), b'aba'), type(re.sub('a', lambda m: S('x'), 'aba')).__name__))
attempt('call empty', lambda: (re.sub('a', lambda m: '', 'aba'), re.sub(b'a', lambda m: b'', b'aba'), re.subn(b'a', lambda m: None, b'aba')))
attempt('call float', lambda: re.sub('a', lambda m: 1.5, 'aba'))
attempt('call list', lambda: re.sub(b'a', lambda m: [120], b'aba'))
attempt('call raises', lambda: re.sub('a', lambda m: 1 // 0, 'aba'))
attempt('template none bytes', lambda: re.sub(b'a', None, b'aba'))
attempt('template list', lambda: re.sub('a', ['x'], 'aba'))
attempt('template float nomatch', lambda: re.sub('q', 1.5, 'aba'))
attempt('template bad subject', lambda: re.sub('a', 5, 5))
attempt('template then subject', lambda: re.sub('a', 'x', 5))
attempt('template kw', lambda: (re.sub('a', repl='x', string='aba'), re.sub(pattern='a', repl=lambda m: 'y', string='aba', count=1), re.compile('a').sub(repl='z', string='aba')))
attempt('expand kinds', lambda: (re.match('(a)', 'a').expand('<\\1>'), re.match(b'(a)', b'a').expand(b'<\\1>'), re.match(b'(a)', b'a').expand(bytearray(b'<\\1>'))))
attempt('expand mixed', lambda: re.match('(a)', 'a').expand(b'<\\1>'))
attempt('expand mixed text', lambda: re.match(b'(a)', b'a').expand('<\\1>'))
attempt('expand int', lambda: re.match('(a)', 'a').expand(5))
attempt('extended', lambda: (changed(lambda c: c.__setitem__(slice(None, None, 3), b'')), changed(lambda c: c.__setitem__(slice(-1, None, -3), b'')), changed(lambda c: c.__setitem__(slice(1, 5, 2), bytearray())), changed(lambda c: c.__setitem__(slice(None, None, 2), ())), changed(lambda c: c.__setitem__(slice(None, None, 2), iter(()))), changed(lambda c: c.__setitem__(slice(0, 0, 2), b''))))
attempt('extended zero', lambda: changed(lambda c: c.__setitem__(slice(None, None, 2), 0)))
attempt('extended self', lambda: changed(lambda c: c.__setitem__(slice(None, None, 1), c)))
attempt('iadd empty other', lambda: changed(lambda c: c.__iadd__(b'')))
attempt('empty ops', lambda: (bytearray() + bytearray(), bytearray() * 5, bytearray(b'a') * 0, 3 * bytearray(b'ab'), True * bytearray(b'a')))


# Substitution counts the pieces it joins as CPython does, and a match
# over a buffer reads its groups where they now are.
def live():
    b = bytearray(b'\xff\xffab\xffc')
    m = re.search(b'(a)(b)\xff(c)', b)
    b[2] = 0xe9
    b[5] = 0xfe
    return m.groups(), m.group(), m.span(3)


attempt('empty matches', lambda: (re.sub('x*', '-', 'abxd'), re.sub('', '-', 'abc'), re.sub(b'', lambda m: None, b'ab'), re.subn('x*', '-', 'abxd'), re.sub('a|', 'Z', 'baab')))
attempt('empty bad', lambda: re.sub('', b'-', 'abc'))
attempt('empty later', lambda: re.sub('x*', lambda m: 5 if m.start() else '', 'abxd'))
attempt('empty later 2', lambda: re.sub('x*', lambda m: 5 if m.start() > 1 else '', 'abxd'))
attempt('empty later none', lambda: re.sub('x*', lambda m: 5 if m.start() > 1 else None, 'abxd'))
attempt('empty end', lambda: re.sub('$', lambda m: 5, 'ab'))
attempt('count', lambda: (re.sub('a', 'x', 'aaa', 2), re.sub('a', 'x', 'aaa', count=1), re.subn('a', 'x', 'aaa', 2)))
attempt('count bad later', lambda: re.sub('a', lambda m: 'x' if m.start() < 2 else 5, 'aaa', 2))
attempt('escapes', lambda: (re.sub('a', '\\n', 'a'), re.sub('(a)(b)', '\\2\\1', 'ab'), re.sub('(?P<x>a)', '[\\g<x>]', 'a'), re.sub('(a)', '\\g<1>0', 'a'), re.sub('a', '\\\\', 'a'), re.sub(b'(a)', b'\\1\\1', b'a')))
attempt('g only', lambda: re.sub('a', 'g', 'a'))
attempt('str kinds', lambda: (re.sub('a', 'x', 'aba'), re.sub(b'a', b'x', b'aba'), re.sub(b'a', b'x', bytearray(b'aba')), re.sub(b'a', bytearray(b'x'), bytearray(b'aba')), re.sub(b'a', memoryview(b'x'), b'aba')))
attempt('types', lambda: [type(x).__name__ for x in (re.sub(b'a', b'x', bytearray(b'aba')), re.sub(b'q', b'x', bytearray(b'aba')), re.sub('q', 'x', 'aba'), re.subn(b'a', bytearray(b'x'), bytearray(b'a'))[0])])
attempt('nomatch bad', lambda: (re.sub('q', b'x', 'aba'), re.sub(b'q', 'x', b'aba'), re.sub('q', lambda m: 5, 'aba')))
attempt('nomatch group', lambda: re.sub('(q)', b'\\1', 'aba'))
attempt('span text', lambda: (lambda m: (m.group(), m.span(), m.start(1), m.string))(re.search(b'\xe9(b)', bytearray(b'a\xff\xe9bc'))))
attempt('span text mutated', lambda: live())


# What stands after `*` or `+` and derives from bytearray is asked first
# only for what its own class says; one that says nothing is a count by
# its `__index__`, or a buffer, like any other.
class Twice(bytearray):
    def __index__(self):
        return 2


class TwiceBytes(bytes):
    def __index__(self):
        return 2


class TwiceList(list):
    def __index__(self):
        return 2


class TwiceText(str):
    def __index__(self):
        return 2


class TwiceTuple(tuple):
    def __index__(self):
        return 2


class Mine(bytearray):
    def __rmul__(self, other):
        return 'mine rmul'

    def __radd__(self, other):
        return 'mine radd'


class MineTwice(bytearray):
    def __index__(self):
        return 3

    def __rmul__(self, other):
        return 'mine twice rmul'


class Shy(bytearray):
    def __rmul__(self, other):
        return NotImplemented

    def __radd__(self, other):
        return NotImplemented


class ShyTwice(bytearray):
    def __index__(self):
        return 2

    def __rmul__(self, other):
        return NotImplemented


class Forward(bytearray):
    def __mul__(self, other):
        return 'forward mul'


class ForwardTwice(bytearray):
    def __index__(self):
        return 2

    def __mul__(self, other):
        return 'forward twice mul'


class Adds(bytearray):
    def __add__(self, other):
        return 'adds add'


class MineBytes(bytes):
    def __radd__(self, other):
        return 'bytes radd'

    def __rmul__(self, other):
        return 'bytes rmul'


class ShyBytes(bytes):
    def __radd__(self, other):
        return NotImplemented


class Inherits(Twice):
    pass


class InheritsMine(Mine):
    pass


class UserMul:
    def __mul__(self, other):
        return 'user mul'


class UserMulTwice:
    def __index__(self):
        return 2

    def __mul__(self, other):
        return 'user twice mul'


def times(count):
    b = bytearray(b'a')
    b *= count
    return b


def plus(other):
    b = bytearray(b'a')
    b += other
    return b


attempt('count sub', lambda: (bytearray(b'a') * Twice(), bytearray(b'a') * Twice(b'xyz'), times(Twice()), times(Inherits(b'x')), bytearray(b'a') * Inherits()))
attempt('count sub left', lambda: Twice(b'q') * bytearray(b'a'))
attempt('count sub both', lambda: (Twice(b'q') * Twice(b'r'), Twice(b'q') * 3, 3 * Twice(b'q'), Twice(b'a') + Twice(b'b')))
attempt('count sub float', lambda: Twice(b'a') * 1.5)
attempt('float count sub', lambda: 1.5 * Twice(b'a'))
attempt('plain sub', lambda: bytearray(b'a') * Sub(b'x'))
attempt('plain sub imul', lambda: times(Sub(b'x')))
attempt('plain both', lambda: bytearray(b'a') * bytearray(b'x'))
attempt('own rmul', lambda: (bytearray(b'a') * Mine(b'x'), times(Mine(b'x')), bytearray(b'a') * MineTwice(b'x'), times(MineTwice(b'x')), bytearray(b'a') * InheritsMine(b'x'), times(InheritsMine(b'x'))))
attempt('own radd', lambda: (bytearray(b'a') + Mine(b'x'), plus(Mine(b'x')), bytearray(b'a') + InheritsMine(b'x'), b'a' + Mine(b'x'), b'a' * Mine(b'x'), 2 * Mine(b'x')))
attempt('own left', lambda: (Mine(b'x') + bytearray(b'a'), Mine(b'x') * 2, type(Mine(b'x') * 2).__name__))
attempt('shy mul', lambda: bytearray(b'a') * Shy(b'x'))
attempt('shy imul', lambda: times(Shy(b'x')))
attempt('shy count', lambda: (bytearray(b'a') * ShyTwice(b'x'), times(ShyTwice(b'x'))))
attempt('shy add', lambda: (bytearray(b'a') + Shy(b'x'), plus(Shy(b'x'))))
attempt('sequence counts', lambda: (bytearray(b'a') * TwiceBytes(b'x'), bytearray(b'a') * TwiceList([1]), bytearray(b'a') * TwiceText('x'), bytearray(b'a') * TwiceTuple((1,)), times(TwiceBytes(b'x')), times(TwiceList([1])), times(TwiceText('x'))))
attempt('sequence first bytes', lambda: TwiceBytes(b'x') * bytearray(b'a'))
attempt('sequence first list', lambda: TwiceList([1]) * bytearray(b'a'))
attempt('sequence first text', lambda: TwiceText('x') * bytearray(b'a'))
attempt('sequence by count', lambda: (b'a' * Twice(b'x'), [1] * Twice(b'x'), 'a' * Twice(b'x'), (1,) * Twice(b'x'), b'a' + Twice(b'x'), b'a' + Sub(b'x'), type(b'a' + Sub(b'x')).__name__))
attempt('sequence by plain', lambda: 'a' * Sub(b'x'))
attempt('forward only', lambda: bytearray(b'a') * Forward(b'x'))
attempt('forward only imul', lambda: times(Forward(b'x')))
attempt('forward only count', lambda: bytearray(b'a') * ForwardTwice(b'x'))
attempt('forward only by count', lambda: (Twice(b'q') * Forward(b'x'), Twice(b'q') * ForwardTwice(b'xy'), Forward(b'x') * bytearray(b'a'), 2 * Forward(b'x')))
attempt('forward only bytes', lambda: b'a' * Forward(b'x'))
attempt('forward only bytes count', lambda: b'a' * ForwardTwice(b'x'))
attempt('add only', lambda: (bytearray(b'a') + Adds(b'x'), plus(Adds(b'x')), b'a' + Adds(b'x'), Adds(b'x') + b'a'))
attempt('bytes own', lambda: (bytearray(b'a') + MineBytes(b'x'), plus(MineBytes(b'x')), bytearray(b'a') * MineBytes(b'x'), times(MineBytes(b'x')), bytearray(b'a') + ShyBytes(b'x'), plus(ShyBytes(b'x'))))
attempt('user mul', lambda: bytearray(b'a') * UserMul())
attempt('user mul count', lambda: (bytearray(b'a') * UserMulTwice(), times(UserMulTwice()), UserMul() * bytearray(b'a')))
attempt('views', lambda: (bytearray(b'a') + memoryview(b'x'), bytearray(b'a') + array.array('B', [65]), plus(memoryview(b'x'))))
attempt('view count', lambda: bytearray(b'a') * memoryview(b'x'))
attempt('view first', lambda: memoryview(b'x') * bytearray(b'a'))
attempt('view first count', lambda: memoryview(b'x') * Twice(b'a'))
attempt('sub index', lambda: (bytearray(b'abc')[Twice()], bytearray(b'abc')[Twice():], Sub(b'abc')[Inherits()]))

# A pattern is text or bytes; a buffer that can change is no key to keep
# a compiled pattern by, and a template with an escape in it is plain
# bytes or text by the time it is joined.
class Hashed(bytearray):
    def __hash__(self):
        return 1


attempt('pattern bytearray', lambda: re.compile(bytearray(b'a')))
attempt('pattern bytearray sub', lambda: re.sub(bytearray(b'a'), b'x', b'aba'))
attempt('pattern bytearray search', lambda: re.search(bytearray(b'a'), b'aba'))
attempt('pattern view', lambda: re.compile(memoryview(b'a')))
attempt('pattern view sub', lambda: re.sub(memoryview(b'a'), b'x', b'aba'))
attempt('pattern view of bytearray', lambda: re.compile(memoryview(bytearray(b'a'))))
attempt('pattern hashed', lambda: re.compile(Hashed(b'a')))
attempt('pattern list', lambda: re.compile(['a']))
attempt('pattern dict', lambda: re.findall({}, 'a'))
attempt('pattern set', lambda: re.split(set(), 'a'))
attempt('pattern tuple', lambda: re.match(('a',), 'a'))
attempt('pattern tuple of list', lambda: re.fullmatch((['a'],), 'a'))
attempt('pattern int', lambda: re.search(3, 'a'))
attempt('pattern none', lambda: re.compile(None))
attempt('pattern float', lambda: re.finditer(1.5, 'a'))
attempt('pattern subclasses', lambda: (re.compile(B(b'a')).pattern, re.compile(S('a')).pattern, re.sub(B(b'a'), b'x', b'aba'), re.sub(S('a'), 'x', 'aba'), re.search(S('a'), 'aba').group()))
attempt('pattern subclass mixed', lambda: re.sub(B(b'a'), 'x', 'aba'))
attempt('escape kinds', lambda: (re.escape('a.b'), re.escape(b'a.b'), re.escape(bytearray(b'a.b')), re.escape(memoryview(b'a.b')), re.escape(B(b'a.')), re.escape(S('a.'))))
attempt('escape list', lambda: re.escape(['a']))
attempt('escape int', lambda: re.escape(3))
attempt('escape none', lambda: re.escape(None))
attempt('escape tuple', lambda: re.escape((['a'],)))
attempt('template escape view', lambda: re.sub('a', memoryview(b'\\n'), 'aba'))
attempt('template escape bytearray', lambda: re.sub('a', bytearray(b'\\n'), 'aba'))
attempt('template escape bytes', lambda: re.sub('a', b'\\n', 'aba'))
attempt('template escape text', lambda: re.sub(b'a', '\\n', b'aba'))
attempt('template escape text sub', lambda: re.sub(b'a', S('\\n'), b'aba'))
attempt('template plain text sub', lambda: re.sub(b'a', S('n'), b'aba'))
attempt('template escape bytes sub', lambda: re.sub('a', B(b'\\n'), 'aba'))
attempt('template plain bytes sub', lambda: re.sub('a', B(b'n'), 'aba'))
attempt('template escape ok', lambda: (re.sub(b'a', memoryview(b'\\n'), b'aba'), re.sub(b'a', bytearray(b'\\\\'), b'aba'), re.sub(b'(a)', bytearray(b'<\\1>'), bytearray(b'aba'))))
attempt('template tuple of list', lambda: re.sub('a', (['x'],), 'aba'))
attempt('template set', lambda: re.sub('a', set(), 'aba'))
attempt('template tuple', lambda: re.sub('a', ('x',), 'aba'))
attempt('template hashed', lambda: (re.sub(b'a', Hashed(b'x'), b'aba'), re.sub(b'(a)', Hashed(b'<\\1>'), b'aba')))


# A class deriving from bytearray that says something of `*` or `+` itself
# answers for what stands before the operator, as a number's class does;
# `+=` makes an object of any class deriving from bytearray longer at
# once, and `*=` on one that says something of `*` gives what `*` gives.
class Deep(Mine):
    def __radd__(self, other):
        return 'deep radd'

    def __rmul__(self, other):
        return 'deep rmul'


class Same(Mine):
    pass


def times_kept(b, count):
    c = b
    b *= count
    return c is b, b, c


def plus_kept(b, other):
    c = b
    b += other
    return c is b, b, c


attempt('left own same', lambda: (Mine(b'a') + Mine(b'x'), Mine(b'a') + Same(b'x'), Same(b'a') + Mine(b'x'), Deep(b'a') + Mine(b'x'), Mine(b'a') + Sub(b'x'), Forward(b'a') + Forward(b'x')))
attempt('left own deeper', lambda: (Mine(b'a') + Deep(b'x'), Mine(b'a') * Deep(b'x'), times_kept(Mine(b'a'), Deep(b'x'))))
attempt('left own count', lambda: (Mine(b'a') * 2, type(Mine(b'a') * 2).__name__, Adds(b'a') * 2, Adds(b'a') * Mine(b'x'), Forward(b'a') + Mine(b'x'), Sub(b'a') + Mine(b'x'), Sub(b'a') * Mine(b'x')))
attempt('left own times same', lambda: Mine(b'a') * Mine(b'x'))
attempt('left own times kin', lambda: Mine(b'a') * Same(b'x'))
attempt('left own times above', lambda: Deep(b'a') * Mine(b'x'))
attempt('left own times plain', lambda: Mine(b'a') * Sub(b'x'))
attempt('left own times text', lambda: Mine(b'a') * 'x')
attempt('left own times other', lambda: Mine(b'a') * Repeat())
attempt('left own imul other', lambda: times_kept(Mine(b'a'), Repeat()))
attempt('left own plus other', lambda: Mine(b'a') + Repeat())
attempt('left own plus text', lambda: Mine(b'a') + 'x')
attempt('left own iadd other', lambda: plus_kept(Mine(b'a'), Repeat()))
attempt('left plain', lambda: (Sub(b'a') * Repeat(), Sub(b'a') + Repeat(), times_kept(Sub(b'a'), Repeat()), times_kept(Sub(b'a'), Mine(b'x'))))
attempt('left plain iadd other', lambda: plus_kept(Sub(b'a'), Repeat()))
attempt('imul kept', lambda: (times_kept(bytearray(b'a'), 2), times_kept(Sub(b'a'), 2), times_kept(bytearray(b'a'), True), times_kept(Mine(b'a'), 2), times_kept(Forward(b'a'), 2)))
attempt('iadd kept', lambda: (plus_kept(bytearray(b'a'), b'x'), plus_kept(bytearray(b'a'), bytearray(b'x')), plus_kept(bytearray(b'a'), Sub(b'x')), plus_kept(bytearray(b'a'), memoryview(b'x')), plus_kept(bytearray(b'a'), array.array('B', [65])), plus_kept(bytearray(b'a'), array.array('H', [65]))))
attempt('iadd kept sub', lambda: (plus_kept(Sub(b'a'), array.array('B', [65])), plus_kept(Sub(b'a'), Sub(b'x')), plus_kept(Sub(b'a'), Mine(b'x')), plus_kept(Mine(b'a'), b'x'), plus_kept(Mine(b'a'), Mine(b'x')), plus_kept(Mine(b'a'), Deep(b'x')), plus_kept(Forward(b'a'), b'x'), plus_kept(Adds(b'a'), b'x'), plus_kept(Adds(b'a'), Mine(b'x')), plus_kept(Sub(), Sub())))
attempt('iadd asked', lambda: (plus_kept(bytearray(b'a'), Mine(b'x')), plus_kept(bytearray(b'a'), MineBytes(b'x'))))
attempt('add buffers', lambda: (bytearray(b'a') + array.array('B', [65]), type(Sub(b'a') + array.array('B', [65])).__name__, bytearray(b'a') + array.array('H', [65])))
attempt('add text', lambda: bytearray(b'a') + 'x')
attempt('add list', lambda: Sub(b'a') + [1])
attempt('add none', lambda: bytearray(b'a') + None)
attempt('compiled flags', lambda: (re.compile(re.compile('a')).pattern, re.sub(re.compile('a'), 'x', 'aba'), re.compile(re.compile('a'), 0).pattern))
attempt('compiled flags given', lambda: re.compile(re.compile('a'), re.I))
attempt('compiled flags sub', lambda: re.sub(re.compile('a'), 'x', 'aba', flags=re.I))
attempt('compiled flags search', lambda: re.search(re.compile(b'a'), b'aba', re.M))


# An array of a class that says something of `*` or `+` itself is asked
# first, like any other class of the program's; a class whose own `*`
# declines is repeated in place by `*=` after all, with each method asked
# once; and a sequence of a class whose `*` declined is not asked again.
calls = []


def counted(f):
    del calls[:]
    result = f()
    return result, list(calls)


class ArrayOwn(array.array):
    def __rmul__(self, other):
        return 'array rmul'

    def __radd__(self, other):
        return 'array radd'


class ArrayOwnTwice(array.array):
    def __index__(self):
        return 2

    def __rmul__(self, other):
        return 'array twice rmul'


class ArrayPlain(array.array):
    pass


class ArrayPlainTwice(array.array):
    def __index__(self):
        return 2


class ArrayShy(array.array):
    def __rmul__(self, other):
        return NotImplemented

    def __radd__(self, other):
        return NotImplemented


class Declining(bytearray):
    def __mul__(self, other):
        calls.append('declining mul')
        return NotImplemented


class DecliningBoth(bytearray):
    def __mul__(self, other):
        calls.append('both mul')
        return NotImplemented

    def __rmul__(self, other):
        calls.append('both rmul')
        return NotImplemented


class DecliningAdd(bytearray):
    def __add__(self, other):
        calls.append('declining add')
        return NotImplemented


class DecliningDeep(Declining):
    def __rmul__(self, other):
        calls.append('deep rmul')
        return 'deep rmul'


class DecliningDeepShy(Declining):
    def __rmul__(self, other):
        calls.append('deep shy rmul')
        return NotImplemented


class Answers(bytearray):
    def __mul__(self, other):
        calls.append('answers mul')
        return 'answers mul'


class Asked:
    def __rmul__(self, other):
        calls.append('asked rmul')
        return 'asked rmul'

    def __radd__(self, other):
        calls.append('asked radd')
        return 'asked radd'


class Quiet:
    def __rmul__(self, other):
        calls.append('quiet rmul')
        return NotImplemented


class QuietTwice:
    def __index__(self):
        return 2

    def __rmul__(self, other):
        calls.append('quiet twice rmul')
        return NotImplemented


class TextMul(str):
    def __mul__(self, other):
        calls.append('text mul')
        if isinstance(other, int):
            return 'intercepted'
        return NotImplemented


class TextRight(str):
    def __rmul__(self, other):
        calls.append('text rmul')
        return NotImplemented


class TextCount(str):
    def __index__(self):
        return 3

    def __mul__(self, other):
        calls.append('text count mul')
        return NotImplemented


class ListMul(list):
    def __mul__(self, other):
        calls.append('list mul')
        return NotImplemented


class BytesMul(bytes):
    def __mul__(self, other):
        calls.append('bytes mul')
        if isinstance(other, int):
            return 'bytes intercepted'
        return NotImplemented


class IntMul(int):
    def __mul__(self, other):
        calls.append('int mul')
        return NotImplemented


class IntMulOwn(int):
    def __mul__(self, other):
        calls.append('int own mul')
        return 'int own mul'


attempt('array own', lambda: (bytearray(b'x') * ArrayOwn('B', [65]), times_kept(bytearray(b'x'), ArrayOwn('B', [65])), bytearray(b'x') * ArrayOwnTwice('B', [65]), times_kept(bytearray(b'x'), ArrayOwnTwice('B', [65])), bytearray(b'x') + ArrayOwn('B', [65]), plus_kept(bytearray(b'x'), ArrayOwn('B', [65]))))
attempt('array own bytes', lambda: (b'x' + ArrayOwn('B', [65]), b'x' * ArrayOwn('B', [65]), b'x' + ArrayPlain('B', [65]), b'x' + array.array('B', [65]), b'x' + memoryview(b'y')))
attempt('array plain', lambda: (bytearray(b'x') + ArrayPlain('B', [65]), plus_kept(bytearray(b'x'), ArrayPlain('B', [65])), bytearray(b'x') * ArrayPlainTwice('B', [65]), bytearray(b'x') + ArrayShy('B', [65]), plus_kept(bytearray(b'x'), ArrayShy('B', [65])), plus_kept(Sub(b'x'), ArrayOwn('B', [65]))))
attempt('array plain times', lambda: bytearray(b'x') * ArrayPlain('B', [65]))
attempt('array shy times', lambda: bytearray(b'x') * ArrayShy('B', [65]))
attempt('declined imul', lambda: counted(lambda: times_kept(Declining(b'x'), 2)))
attempt('declined imul more', lambda: (counted(lambda: times_kept(Declining(b'x'), 3)), counted(lambda: times_kept(Declining(b'x'), True)), counted(lambda: times_kept(DecliningBoth(b'x'), 2)), counted(lambda: times_kept(Declining(b'x'), Twice(b'y'))), counted(lambda: times_kept(Declining(b'x'), QuietTwice()))))
attempt('declined mul', lambda: counted(lambda: Declining(b'x') * 2))
attempt('declined rmul', lambda: (counted(lambda: 2 * Declining(b'x')), counted(lambda: Twice(b'x') * Declining(b'yz')), counted(lambda: 3 * Declining(b'y'))))
attempt('declined both mul', lambda: counted(lambda: DecliningBoth(b'x') * 2))
attempt('declined both rmul', lambda: counted(lambda: 2 * DecliningBoth(b'x')))
attempt('declined both same', lambda: counted(lambda: DecliningBoth(b'x') * DecliningBoth(b'y')))
attempt('declined asked', lambda: (counted(lambda: times_kept(Declining(b'x'), Asked())), counted(lambda: Declining(b'x') * Asked())))
attempt('declined imul text', lambda: counted(lambda: times_kept(Declining(b'x'), 'a')))
attempt('declined mul text', lambda: counted(lambda: Declining(b'x') * 'a'))
attempt('declined mul same', lambda: counted(lambda: Declining(b'x') * Declining(b'y')))
attempt('declined imul same', lambda: counted(lambda: times_kept(Declining(b'x'), Declining(b'y'))))
attempt('declined imul float', lambda: counted(lambda: times_kept(Declining(b'x'), 1.5)))
attempt('declined imul quiet', lambda: counted(lambda: times_kept(Declining(b'x'), Quiet())))
attempt('declined imul plain', lambda: counted(lambda: times_kept(Declining(b'x'), Sub(b'y'))))
attempt('declined imul answers', lambda: counted(lambda: times_kept(Declining(b'x'), Answers(b'y'))))
attempt('declined mul count', lambda: counted(lambda: Declining(b'x') * Twice(b'y')))
attempt('declined deeper', lambda: counted(lambda: times_kept(Declining(b'x'), DecliningDeep(b'y'))))
attempt('declined deeper shy', lambda: counted(lambda: times_kept(Declining(b'x'), DecliningDeepShy(b'y'))))
attempt('declined after', lambda: (counted(lambda: bytearray(b'x') * Declining(b'y')), counted(lambda: times_kept(Sub(b'x'), Declining(b'y')))))
attempt('declined after bytes', lambda: counted(lambda: b'x' * Declining(b'y')))
attempt('declined add', lambda: counted(lambda: DecliningAdd(b'x') + b'y'))
attempt('declined add same', lambda: counted(lambda: DecliningAdd(b'x') + DecliningAdd(b'y')))
attempt('declined iadd', lambda: (counted(lambda: plus_kept(DecliningAdd(b'x'), b'y')), counted(lambda: DecliningAdd(b'x') + Asked())))
attempt('answers imul', lambda: (counted(lambda: times_kept(Answers(b'x'), 2)), counted(lambda: times_kept(Answers(b'x'), Asked()))))
attempt('quiet imul', lambda: counted(lambda: times_kept(bytearray(b'x'), Quiet())))
attempt('quiet count imul', lambda: counted(lambda: times_kept(bytearray(b'x'), QuietTwice())))
attempt('text declined', lambda: counted(lambda: TextMul('ab') * Twice(b'x')))
attempt('text declined plain', lambda: counted(lambda: TextMul('ab') * bytearray(b'x')))
attempt('text answers', lambda: (counted(lambda: TextMul('ab') * 2), counted(lambda: TextRight('ab') * Twice(b'x')), counted(lambda: 'ab' * Twice(b'x')), counted(lambda: Twice(b'x') * TextMul('ab')), counted(lambda: TextCount('ab') * bytearray(b'x'))))
attempt('list declined', lambda: counted(lambda: ListMul([1]) * Twice(b'x')))
attempt('bytes declined', lambda: counted(lambda: BytesMul(b'ab') * Twice(b'x')))
attempt('text after', lambda: counted(lambda: bytearray(b'x') * TextMul('ab')))
attempt('text after imul', lambda: counted(lambda: times_kept(bytearray(b'x'), TextMul('ab'))))
attempt('text count after', lambda: counted(lambda: bytearray(b'x') * TextCount('ab')))
attempt('int declined', lambda: (counted(lambda: bytearray(b'x') * IntMul(2)), counted(lambda: times_kept(bytearray(b'x'), IntMul(2))), counted(lambda: IntMul(2) * bytearray(b'x')), counted(lambda: IntMulOwn(2) * bytearray(b'x')), counted(lambda: bytearray(b'x') * IntMulOwn(2))))


# `*=` of a class that says something of `*` itself asks what is multiplied
# by once, whatever the class's own `*` does then: passes it on to what it
# derives from, declines, or raises.
def tally(name, f):
    del calls[:]
    try:
        print(name, repr(f()), calls)
    except Exception as e:
        print(name, type(e).__name__, e, calls)


class Passes(bytearray):
    def __mul__(self, other):
        calls.append('passes mul')
        return super().__mul__(other)


class PassesDeep(Passes):
    def __index__(self):
        return 2

    def __rmul__(self, other):
        calls.append('passes deep rmul')
        return NotImplemented


class PassesDeeper(PassesDeep):
    pass


class PassesAnswers(PassesDeep):
    def __rmul__(self, other):
        calls.append('passes answers rmul')
        return 'passes answers'


class PassesBack(PassesDeep):
    def __rmul__(self, other):
        calls.append('passes back rmul')
        return super().__rmul__(other)


class PassesPlain(Passes):
    def __index__(self):
        return 2


class PassesBoth(bytearray):
    def __mul__(self, other):
        calls.append('both passes mul')
        return bytearray.__mul__(self, other)

    def __rmul__(self, other):
        calls.append('both passes rmul')
        return bytearray.__rmul__(self, other)


class PassesBothDeep(PassesBoth):
    def __index__(self):
        return 3

    def __rmul__(self, other):
        calls.append('both passes deep rmul')
        return NotImplemented


class PassesTwice(bytearray):
    def __mul__(self, other):
        calls.append('passes twice mul')
        super().__mul__(other)
        return super().__mul__(other)


class PassesTwiceDeep(PassesTwice):
    def __index__(self):
        return 2

    def __rmul__(self, other):
        calls.append('passes twice deep rmul')
        return NotImplemented


class Catches(bytearray):
    def __mul__(self, other):
        calls.append('catches mul')
        try:
            return super().__mul__(other)
        except TypeError:
            return NotImplemented


class CatchesDeep(Catches):
    def __rmul__(self, other):
        calls.append('catches deep rmul')
        return NotImplemented


class CatchesCount(Catches):
    def __index__(self):
        return 3

    def __rmul__(self, other):
        calls.append('catches count rmul')
        return NotImplemented


class After(bytearray):
    def __rmul__(self, other):
        calls.append('after rmul')
        return NotImplemented


class AfterDeep(After):
    def __index__(self):
        return 2

    def __rmul__(self, other):
        calls.append('after deep rmul')
        return NotImplemented


class AfterPlain(After):
    def __index__(self):
        return 2


class Throws(bytearray):
    def __mul__(self, other):
        calls.append('throws mul')
        raise ValueError('no')


class ThrowsDeep(Throws):
    def __index__(self):
        return 2

    def __rmul__(self, other):
        calls.append('throws deep rmul')
        return NotImplemented


class Thrice(bytearray):
    def __mul__(self, other):
        calls.append('thrice mul')
        return bytearray.__mul__(self, 3)


class ThriceDeep(Thrice):
    def __rmul__(self, other):
        calls.append('thrice deep rmul')
        return NotImplemented


class Anew(bytearray):
    def __mul__(self, other):
        calls.append('anew mul')
        return bytearray(self) * other


class AnewDeep(Anew):
    def __index__(self):
        return 2

    def __rmul__(self, other):
        calls.append('anew deep rmul')
        return NotImplemented


class PassesAdd(bytearray):
    def __add__(self, other):
        calls.append('passes add')
        return super().__add__(other)


class PassesAddDeep(PassesAdd):
    def __radd__(self, other):
        calls.append('passes add deep radd')
        return NotImplemented


def times_going(make, count):
    b = make(b'ab')
    going = iter(b)
    next(going)
    c = b
    b *= count
    return c is b, bytes(c), list(going)


tally('passes imul deep', lambda: times_kept(Passes(b'x'), PassesDeep(b'y')))
tally('passes imul deeper', lambda: times_kept(Passes(b'x'), PassesDeeper(b'y')))
tally('passes imul answers', lambda: times_kept(Passes(b'x'), PassesAnswers(b'y')))
tally('passes imul back', lambda: times_kept(Passes(b'x'), PassesBack(b'y')))
tally('passes imul plain', lambda: times_kept(Passes(b'x'), PassesPlain(b'y')))
tally('passes imul count', lambda: times_kept(Passes(b'x'), 2))
tally('passes imul same', lambda: times_kept(Passes(b'x'), Passes(b'y')))
tally('passes imul asked', lambda: times_kept(Passes(b'x'), Asked()))
tally('passes imul quiet', lambda: times_kept(Passes(b'x'), QuietTwice()))
tally('passes mul', lambda: (Passes(b'x') * 2, 2 * Passes(b'x'), Passes(b'x') * PassesPlain(b'y'), Passes(b'x') * QuietTwice()))
tally('passes deep imul', lambda: times_kept(PassesDeep(b'x'), PassesDeeper(b'y')))
tally('passes deep imul answers', lambda: times_kept(PassesDeep(b'x'), PassesAnswers(b'y')))
tally('passes deep imul above', lambda: times_kept(PassesDeep(b'x'), Passes(b'y')))
tally('passes deeper imul', lambda: times_kept(PassesDeeper(b'x'), PassesDeep(b'y')))
tally('passes deep imul same', lambda: times_kept(PassesDeep(b'x'), PassesDeep(b'y')))
tally('passes deep imul count', lambda: times_kept(PassesDeep(b'x'), 3))
tally('both passes imul deep', lambda: times_kept(PassesBoth(b'x'), PassesBothDeep(b'y')))
tally('both passes imul count', lambda: times_kept(PassesBoth(b'x'), 2))
tally('both passes rmul', lambda: (2 * PassesBoth(b'x'), bytearray(b'x') * PassesBoth(b'y')))
tally('both passes after imul', lambda: times_kept(bytearray(b'x'), PassesBothDeep(b'y')))
tally('passes twice imul deep', lambda: times_kept(PassesTwice(b'x'), PassesTwiceDeep(b'y')))
tally('passes twice imul count', lambda: times_kept(PassesTwice(b'x'), 2))
tally('catches imul deep', lambda: times_kept(Catches(b'x'), CatchesDeep(b'y')))
tally('catches imul count', lambda: times_kept(Catches(b'x'), CatchesCount(b'y')))
tally('catches imul quiet', lambda: times_kept(Catches(b'x'), Quiet()))
tally('catches imul quiet count', lambda: times_kept(Catches(b'x'), QuietTwice()))
tally('catches imul float', lambda: times_kept(Catches(b'x'), 1.5))
tally('catches imul same', lambda: times_kept(Catches(b'x'), Catches(b'y')))
tally('declining imul deep shy', lambda: times_kept(Declining(b'x'), DecliningDeepShy(b'y')))
tally('after imul deep', lambda: times_kept(After(b'x'), AfterDeep(b'y')))
tally('after imul plain', lambda: times_kept(After(b'x'), AfterPlain(b'y')))
tally('after imul quiet count', lambda: times_kept(After(b'x'), QuietTwice()))
tally('after imul quiet', lambda: times_kept(After(b'x'), Quiet()))
tally('after imul same', lambda: times_kept(After(b'x'), After(b'y')))
tally('after imul count', lambda: times_kept(After(b'x'), 2))
tally('after deep imul above', lambda: times_kept(AfterDeep(b'x'), After(b'y')))
tally('after deep imul same', lambda: times_kept(AfterDeep(b'x'), AfterDeep(b'y')))
tally('after mul deep', lambda: After(b'x') * AfterDeep(b'y'))
tally('throws imul deep', lambda: times_kept(Throws(b'x'), ThrowsDeep(b'y')))
tally('after mul deep again', lambda: After(b'x') * AfterDeep(b'y'))
tally('thrice imul deep', lambda: times_kept(Thrice(b'x'), ThriceDeep(b'y')))
tally('thrice imul count', lambda: times_kept(Thrice(b'x'), 2))
tally('anew imul deep', lambda: times_kept(Anew(b'x'), AnewDeep(b'y')))
tally('plain imul deeper', lambda: times_kept(bytearray(b'x'), PassesDeeper(b'y')))
tally('plain imul answers', lambda: times_kept(bytearray(b'x'), PassesAnswers(b'y')))
tally('plain imul catches deep', lambda: times_kept(bytearray(b'x'), CatchesDeep(b'y')))
tally('plain imul after plain', lambda: times_kept(bytearray(b'x'), AfterPlain(b'y')))
tally('passes add', lambda: (PassesAdd(b'x') + b'y', PassesAdd(b'x') + PassesAdd(b'y'), plus_kept(PassesAdd(b'x'), PassesAddDeep(b'y'))))
tally('going catches', lambda: times_going(Catches, CatchesCount(b'y')))
tally('going passes', lambda: times_going(Passes, PassesDeep(b'y')))
tally('going after', lambda: times_going(After, AfterDeep(b'y')))


# `*` and `+` themselves ask in the same order: what stands after first,
# when its class derives from the other's and says its side anew, and then
# not again, whatever the class's own method does with the question.
class PassesAddAnswers(PassesAdd):
    def __radd__(self, other):
        calls.append('passes add answers radd')
        return 'passes add answers'


class Wraps(bytearray):
    def __mul__(self, other):
        calls.append('wraps mul')
        return ('wrapped', super().__mul__(other))

    def __add__(self, other):
        calls.append('wraps add')
        return ('wrapped', super().__add__(other))


class WrapsDeep(Wraps):
    def __rmul__(self, other):
        calls.append('wraps deep rmul')
        return 'deep'

    def __radd__(self, other):
        calls.append('wraps deep radd')
        return 'deep'


class WrapsShy(Wraps):
    def __index__(self):
        return 2

    def __rmul__(self, other):
        calls.append('wraps shy rmul')
        return NotImplemented

    def __radd__(self, other):
        calls.append('wraps shy radd')
        return NotImplemented


class Again(bytearray):
    again = True

    def __mul__(self, other):
        calls.append('again mul')
        if Again.again:
            Again.again = False
            return self * other
        return super().__mul__(other)


class AgainDeep(Again):
    asked = 0

    def __index__(self):
        return 2

    def __rmul__(self, other):
        AgainDeep.asked += 1
        calls.append('again deep rmul %d' % AgainDeep.asked)
        if AgainDeep.asked == 2:
            return 'second answer'
        return NotImplemented


def afresh(f):
    Again.again = True
    AgainDeep.asked = 0
    return f()


tally('passes mul deep', lambda: Passes(b'x') * PassesDeep(b'y'))
tally('passes mul deeper', lambda: Passes(b'x') * PassesDeeper(b'y'))
tally('passes mul answers', lambda: Passes(b'x') * PassesAnswers(b'y'))
tally('passes mul back', lambda: Passes(b'x') * PassesBack(b'y'))
tally('passes deep mul above', lambda: PassesDeep(b'x') * Passes(b'y'))
tally('passes deep mul same', lambda: PassesDeep(b'x') * PassesDeep(b'y'))
tally('both passes mul deep', lambda: PassesBoth(b'x') * PassesBothDeep(b'y'))
tally('passes twice mul deep', lambda: PassesTwice(b'x') * PassesTwiceDeep(b'y'))
tally('catches mul deep', lambda: Catches(b'x') * CatchesDeep(b'y'))
tally('catches mul count', lambda: Catches(b'x') * CatchesCount(b'y'))
tally('catches mul quiet', lambda: Catches(b'x') * Quiet())
tally('declining mul deep shy', lambda: Declining(b'x') * DecliningDeepShy(b'y'))
tally('declining mul deep', lambda: Declining(b'x') * DecliningDeep(b'y'))
tally('throws mul deep', lambda: Throws(b'x') * ThrowsDeep(b'y'))
tally('thrice mul deep', lambda: Thrice(b'x') * ThriceDeep(b'y'))
tally('anew mul deep', lambda: Anew(b'x') * AnewDeep(b'y'))
tally('passes add deep', lambda: PassesAdd(b'x') + PassesAddDeep(b'y'))
tally('passes add answers', lambda: PassesAdd(b'x') + PassesAddAnswers(b'y'))
tally('passes add above', lambda: PassesAddDeep(b'x') + PassesAdd(b'y'))
tally('wraps mul', lambda: Wraps(b'x') * WrapsDeep(b'y'))
tally('wraps add', lambda: Wraps(b'x') + WrapsDeep(b'y'))
tally('wraps mul shy', lambda: Wraps(b'x') * WrapsShy(b'y'))
tally('wraps add shy', lambda: Wraps(b'x') + WrapsShy(b'y'))
tally('wraps imul', lambda: times_kept(Wraps(b'x'), WrapsDeep(b'y')))
tally('wraps imul shy', lambda: times_kept(Wraps(b'x'), WrapsShy(b'y')))
tally('wraps iadd', lambda: plus_kept(Wraps(b'x'), WrapsDeep(b'y')))
tally('wraps said', lambda: (bytearray.__mul__(Wraps(b'x'), WrapsShy(b'y')), bytearray.__mul__(bytearray(b'x'), WrapsShy(b'y')), bytearray.__add__(Wraps(b'x'), WrapsShy(b'y')), bytearray.__add__(bytearray(b'x'), WrapsShy(b'y'))))
tally('plain mul wraps shy', lambda: bytearray(b'x') * WrapsShy(b'y'))
tally('plain mul wraps deep', lambda: bytearray(b'x') * WrapsDeep(b'y'))
tally('plain add wraps shy', lambda: bytearray(b'x') + WrapsShy(b'y'))
tally('plain add wraps deep', lambda: bytearray(b'x') + WrapsDeep(b'y'))
tally('plain imul wraps shy', lambda: times_kept(bytearray(b'x'), WrapsShy(b'y')))
tally('plain iadd wraps shy', lambda: plus_kept(bytearray(b'x'), WrapsShy(b'y')))
tally('plain iadd wraps deep', lambda: plus_kept(bytearray(b'x'), WrapsDeep(b'y')))
tally('again imul', lambda: afresh(lambda: times_kept(Again(b'x'), AgainDeep(b'y'))))
tally('again mul', lambda: afresh(lambda: Again(b'x') * AgainDeep(b'y')))
tally('again imul count', lambda: afresh(lambda: times_kept(Again(b'x'), 2)))


# A class that sets a method to None says that its objects are not to be
# asked that: asking them all the same fails, where a class that says
# nothing there is passed over.
class ClosedDeep(Passes):
    __rmul__ = None

    def __index__(self):
        return 2


class ClosedAddDeep(PassesAdd):
    __radd__ = None


class ClosedAfter(After):
    __rmul__ = None

    def __index__(self):
        return 2


class ClosedMul(bytearray):
    __mul__ = None


class ClosedAdd(bytearray):
    __add__ = None


class ClosedBoth(bytearray):
    __mul__ = None
    __rmul__ = None


class ClosedRight:
    __rmul__ = None
    __radd__ = None

    def __index__(self):
        return 2


class ClosedText(str):
    __mul__ = None


class ClosedRightText(str):
    __rmul__ = None


tally('closed deep imul', lambda: times_kept(Passes(b'x'), ClosedDeep(b'y')))
tally('closed deep mul', lambda: Passes(b'x') * ClosedDeep(b'y'))
tally('closed deep add', lambda: PassesAdd(b'x') + ClosedAddDeep(b'y'))
tally('closed deep iadd', lambda: plus_kept(PassesAdd(b'x'), ClosedAddDeep(b'y')))
tally('closed after imul', lambda: times_kept(After(b'x'), ClosedAfter(b'y')))
tally('closed after mul', lambda: After(b'x') * ClosedAfter(b'y'))
tally('closed after above', lambda: ClosedAfter(b'x') * After(b'y'))
tally('closed after same', lambda: ClosedAfter(b'x') * ClosedAfter(b'y'))
tally('closed after count', lambda: ClosedAfter(b'x') * 2)
tally('closed after counted', lambda: 2 * ClosedAfter(b'x'))
tally('plain closed deep mul', lambda: bytearray(b'x') * ClosedDeep(b'y'))
tally('plain closed deep imul', lambda: times_kept(bytearray(b'x'), ClosedDeep(b'y')))
tally('plain closed deep add', lambda: bytearray(b'x') + ClosedAddDeep(b'y'))
tally('plain closed deep iadd', lambda: plus_kept(bytearray(b'x'), ClosedAddDeep(b'y')))
tally('closed mul', lambda: ClosedMul(b'x') * 2)
tally('closed mul imul', lambda: times_kept(ClosedMul(b'x'), 2))
tally('closed mul counted', lambda: 2 * ClosedMul(b'x'))
tally('closed mul after', lambda: bytearray(b'x') * ClosedMul(b'y'))
tally('closed add', lambda: ClosedAdd(b'x') + b'y')
tally('closed add iadd', lambda: plus_kept(ClosedAdd(b'x'), b'y'))
tally('closed add after bytes', lambda: b'y' + ClosedAdd(b'x'))
tally('closed add after', lambda: bytearray(b'x') + ClosedAdd(b'y'))
tally('closed both', lambda: ClosedBoth(b'x') * 2)
tally('closed both counted', lambda: 2 * ClosedBoth(b'x'))
tally('closed both imul', lambda: times_kept(ClosedBoth(b'x'), 2))
tally('closed right mul', lambda: bytearray(b'x') * ClosedRight())
tally('closed right imul', lambda: times_kept(bytearray(b'x'), ClosedRight()))
tally('closed right add', lambda: bytearray(b'x') + ClosedRight())
tally('closed right iadd', lambda: plus_kept(bytearray(b'x'), ClosedRight()))
tally('closed right passes', lambda: Passes(b'x') * ClosedRight())
tally('closed right passes imul', lambda: times_kept(Passes(b'x'), ClosedRight()))
tally('closed right sub imul', lambda: times_kept(Sub(b'x'), ClosedRight()))
tally('closed text', lambda: bytearray(b'x') * ClosedText('ab'))
tally('closed text first', lambda: ClosedText('ab') * bytearray(b'x'))
tally('closed right text', lambda: bytearray(b'x') * ClosedRightText('ab'))
tally('closed right text first', lambda: ClosedRightText('ab') * bytearray(b'x'))
tally('closed right text count', lambda: ClosedRightText('ab') * Twice(b'x'))
tally('text right first', lambda: TextRight('ab') * bytearray(b'x'))
