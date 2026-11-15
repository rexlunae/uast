# Bytes-like objects where bytes are taken: bytes, a bytearray, a
# memoryview, an object of a class deriving from bytes; and what is none.
import array
import binascii
import hashlib
import io
import struct
import zlib


def attempt(name, f):
    try:
        print(name, repr(f()))
    except Exception as e:
        print(name, type(e).__name__, e)


class B(bytes):
    pass


class Asked:
    def __bytes__(self):
        return b'ab'


# bytes.hex with what is between the bytes.
b = b'abcde'
print(b.hex(), b.hex(':'), b.hex(':', 2), b.hex(':', -2), b.hex('-', 3), b.hex('-', -3), b.hex(':', 0), b.hex(':', 5), b.hex(':', 9), b.hex(':', -9))
print(b.hex(b'_'), b.hex(sep=' '), b.hex(' ', bytes_per_sep=2), b''.hex(':'), b'a'.hex(':'), b'abcdef'.hex(':', 2), b'abcdef'.hex(':', -4))
print(bytearray(b'abc').hex(':'), bytearray(b'abc').hex('.', 2))
for bad in (lambda: b.hex('::'), lambda: b.hex(''), lambda: b.hex(5), lambda: b.hex(None), lambda: b.hex('\xe9'), lambda: b.hex(':', 'x'), lambda: b.hex(b'ab'), lambda: b.hex(':', 1, 2), lambda: b.hex(bytes_per_sep=2)):
    attempt('refused', bad)
print(hashlib.sha1(bytearray(b'abc')).hexdigest(), hashlib.md5(memoryview(b'abc')).hexdigest())
h = hashlib.sha256()
h.update(bytearray(b'a'))
h.update(memoryview(b'bc')[:])
print(h.hexdigest() == hashlib.sha256(b'abc').hexdigest())
for bad in (lambda: hashlib.sha1('abc'), lambda: hashlib.sha1(5), lambda: hashlib.sha1([1]), lambda: hashlib.sha1().update(None)):
    attempt('refused', bad)

# zlib, binascii and struct read any of them.
v = memoryview(b'abcdef')
for name, f in [('from_bytes', lambda: int.from_bytes(v[:2], 'little')), ('unpack', lambda: struct.unpack('>I', v[:4])),
                ('hexlify', lambda: binascii.hexlify(v[:3])), ('zcrc', lambda: zlib.crc32(v)), ('bcrc', lambda: binascii.crc32(v[:2])),
                ('compress', lambda: len(zlib.compress(v))), ('decompress', lambda: zlib.decompress(memoryview(zlib.compress(b'xyz')))),
                ('adler', lambda: zlib.adler32(v)), ('unhexlify', lambda: binascii.unhexlify(memoryview(b'6162'))),
                ('a2b', lambda: binascii.a2b_base64(memoryview(b'YWJj'))), ('b2a', lambda: binascii.b2a_base64(v[:3])),
                ('ba hexlify', lambda: binascii.hexlify(bytearray(b'ab'))), ('ba crc', lambda: zlib.crc32(bytearray(b'ab'))),
                ('ba compress', lambda: len(zlib.compress(bytearray(b'ab')))),
                ('str hexlify', lambda: binascii.hexlify('ab')), ('int crc', lambda: zlib.crc32(5)), ('str compress', lambda: zlib.compress('ab')),
                ]:
    attempt(name, f)
for name in ('hexlify', 'b2a_hex', 'b2a_base64', 'crc32', 'unhexlify', 'a2b_hex', 'a2b_base64'):
    f = getattr(binascii, name)
    for value in (b'6162', bytearray(b'6162'), memoryview(b'6162'), '6162', 5, None, [54, 49], 'é'):
        attempt('%s %s' % (name, type(value).__name__), lambda: f(value))
attempt('crc_hqx', lambda: binascii.crc_hqx('ab', 0))
attempt('crc_hqx', lambda: binascii.crc_hqx(bytearray(b'ab'), 0))
print(binascii.hexlify(b'abcde', ':'), binascii.hexlify(b'abcde', b'-', 2), binascii.hexlify(b'abcde', ':', -2), binascii.hexlify(b'abcde', sep='.', bytes_per_sep=3), binascii.b2a_hex(bytearray(b'ab'), '_'))
attempt('sep', lambda: binascii.hexlify(b'ab', '::'))
attempt('sep', lambda: binascii.hexlify(b'ab', 5))
attempt('sep', lambda: binascii.hexlify(b'ab', '\xe9'))
attempt('sep', lambda: binascii.hexlify(b'ab', None))
for name in ('compress', 'decompress', 'crc32', 'adler32'):
    f = getattr(zlib, name)
    for value in ('ab', 5, None, [97]):
        attempt('zlib %s %s' % (name, type(value).__name__), lambda: f(value))
c = zlib.compressobj()
attempt('compressobj', lambda: len(c.compress(memoryview(b'abc')) + c.compress(bytearray(b'def')) + c.flush()) > 0)
attempt('compressobj str', lambda: zlib.compressobj().compress('abc'))
d = zlib.decompressobj()
attempt('decompressobj', lambda: d.decompress(memoryview(zlib.compress(b'abc'))))
attempt('decompressobj str', lambda: zlib.decompressobj().decompress('abc'))

# The methods of bytes, given each kind.
b = b'xabcabcx'
for label, make in (('bytes', bytes), ('bytearray', bytearray), ('view', memoryview), ('sub', B)):
    ab, x, dash = make(b'ab'), make(b'x'), make(b'-')
    attempt(label + ' find', lambda: (b.find(ab), b.rfind(ab), b.index(ab), b.rindex(ab), b.count(ab)))
    attempt(label + ' in', lambda: (ab in b, make(b'zz') in b, x in bytearray(b)))
    attempt(label + ' startswith', lambda: (b.startswith(x), b.endswith(x), b.startswith(ab, 1), b.startswith((ab, x))))
    attempt(label + ' replace', lambda: (b.replace(ab, dash), b.replace(ab, dash, 1)))
    attempt(label + ' split', lambda: (b.split(ab), b.rsplit(ab, 1), [type(part).__name__ for part in b.partition(ab)], b.rpartition(ab)[::2]))
    attempt(label + ' strip', lambda: (b.strip(x), b.lstrip(x), b.rstrip(x)))
    attempt(label + ' join', lambda: (dash.join([ab, x]) if label != 'view' else None, b'-'.join([ab, x]), bytearray(b'-').join([ab, x])))
    attempt(label + ' prefix', lambda: (b.removeprefix(x), b.removesuffix(x)))
    attempt(label + ' pad', lambda: (b.center(12, dash), b.ljust(10, dash), b.rjust(10, dash)))
    attempt(label + ' translate', lambda: (b.translate(make(bytes(range(256))), x), b.translate(None, ab)))
    attempt(label + ' maketrans', lambda: bytes.maketrans(ab, make(b'AB'))[97:99])
    attempt(label + ' add', lambda: (b + ab, ab + b if label != 'view' else None))
    attempt(label + ' eq', lambda: (ab == b'ab', b'ab' == ab, ab != b'ab', ab < b'b' if label != 'view' else None))
    attempt(label + ' fromhex', lambda: bytes.fromhex('6162') == ab)
    attempt(label + ' decode', lambda: (bytes(ab).decode(), str(ab, 'ascii')))
    attempt(label + ' format', lambda: (b'%s %b' % (ab, x), b'%c' % x if label != 'view' else None))
    attempt(label + ' bytes join str', lambda: ''.join([ab]))
    attempt(label + ' int.from_bytes', lambda: (int.from_bytes(ab, 'big'), int.from_bytes(ab, byteorder='little')))

# What each method takes and refuses.
b = b'xabcabcx'
attempt('pad two', lambda: b.center(12, b'ab'))
attempt('pad str', lambda: b.center(12, '-'))
attempt('pad int', lambda: b.ljust(12, 45))
attempt('pad none', lambda: b.rjust(12, None))
attempt('pad view', lambda: b.ljust(12, memoryview(b'-')))
attempt('pad bytearray2', lambda: b.rjust(12, bytearray(b'--')))
attempt('pad sub', lambda: b.center(12, B(b'-')))
attempt('pad asked', lambda: b.center(12, Asked()))
attempt('join int', lambda: b'-'.join([b'a', 5]))
attempt('join str', lambda: b'-'.join(['a']))
attempt('join asked', lambda: b'-'.join([Asked()]))
attempt('join mixed', lambda: b'-'.join((bytearray(b'a'), memoryview(b'b'), B(b'c'), b'd')))
attempt('join strided', lambda: b'-'.join([memoryview(b'abcd')[::2]]))
attempt('join none', lambda: b'-'.join(None))
attempt('strip asked', lambda: b.strip(Asked()))
attempt('strip int', lambda: b.strip(5))
attempt('strip str', lambda: b.strip('x'))
attempt('strip strided', lambda: b.strip(memoryview(b'xaxb')[::2]))
attempt('find asked', lambda: b.find(Asked()))
attempt('find str', lambda: b.find('a'))
attempt('find none', lambda: b.find(None))
attempt('find strided', lambda: b.find(memoryview(b'abab')[::2]))
attempt('find int', lambda: (b.find(97), b.count(120), b.index(99), b.rfind(98)))
attempt('find big', lambda: b.find(256))
attempt('replace asked', lambda: b.replace(Asked(), b'-'))
attempt('replace str', lambda: b.replace('a', b'-'))
attempt('replace view', lambda: b.replace(memoryview(b'ab'), bytearray(b'-')))
attempt('split asked', lambda: b.split(Asked()))
attempt('split view max', lambda: (b.split(memoryview(b'ab'), 1), b.rsplit(bytearray(b'ab'), maxsplit=1)))
attempt('startswith asked', lambda: b.startswith(Asked()))
attempt('startswith tuple', lambda: (b.startswith((bytearray(b'q'), memoryview(b'x'))), b.endswith((B(b'q'), B(b'x')))))
attempt('startswith str', lambda: b.startswith('x'))
attempt('partition view', lambda: (b.partition(memoryview(b'zz')), b.rpartition(bytearray(b'zz'))))
attempt('partition same', lambda: [type(p).__name__ for p in b.partition(bytearray(b'ab'))])
attempt('partition asked', lambda: b.partition(Asked()))
attempt('prefix asked', lambda: b.removeprefix(Asked()))
attempt('prefix view', lambda: (b.removeprefix(memoryview(b'xa')), b.removesuffix(bytearray(b'cx'))))
attempt('translate asked', lambda: b.translate(None, Asked()))
attempt('translate short', lambda: b.translate(bytearray(b'abc')))
attempt('translate view', lambda: b.translate(memoryview(bytes(range(256))), memoryview(b'x')))
attempt('maketrans asked', lambda: bytes.maketrans(Asked(), b'AB'))
attempt('maketrans view', lambda: bytes.maketrans(memoryview(b'ab'), bytearray(b'AB'))[97:99])
attempt('in asked', lambda: Asked() in b)
attempt('in none', lambda: None in b)
attempt('in str', lambda: 'a' in b)
attempt('in view', lambda: (memoryview(b'ab') in b, memoryview(b'ba') in b, memoryview(b'') in b, bytearray(b'cx') in b, bytearray(b'q') not in b))
attempt('in strided', lambda: memoryview(b'abab')[::2] in b)
attempt('in bool', lambda: (True in b'\x01', False in b'\x01'))
attempt('contains member', lambda: (b.__contains__(bytearray(b'ab')), b.__contains__(98), b.__contains__(b'zz')))
attempt('in sub container', lambda: (bytearray(b'ab') in B(b), memoryview(b'x') in B(b), 120 in B(b)))
attempt('str join', lambda: ''.join([bytearray(b'a')]))
attempt('str join view', lambda: '-'.join(['a', memoryview(b'a')]))
attempt('str join sub', lambda: ''.join([B(b'a')]))
attempt('str of sub', lambda: (str(B(b'ab'), 'ascii'), str(B(b'ab')), repr(B(b'ab'))))
attempt('format sub', lambda: (b'%s|%b|%c' % (B(b'ab'), B(b'x'), B(b'y')), b'%s' % Asked(), b'%b' % Asked()))
attempt('format view', lambda: b'%s|%b' % (memoryview(b'ab'), bytearray(b'x')))
attempt('format c view', lambda: b'%c' % memoryview(b'x'))
attempt('format c bytearray', lambda: b'%c' % bytearray(b'x'))
attempt('hash sub', lambda: hashlib.md5(B(b'ab')).hexdigest() == hashlib.md5(b'ab').hexdigest())
attempt('hash asked', lambda: hashlib.md5(Asked()))
attempt('zlib sub', lambda: zlib.crc32(B(b'ab')) == zlib.crc32(b'ab'))
attempt('zlib asked', lambda: zlib.crc32(Asked()))
attempt('hexlify sub', lambda: binascii.hexlify(B(b'ab')))
attempt('struct sub', lambda: struct.unpack('<H', B(b'ab')))
attempt('struct asked', lambda: struct.unpack('<H', Asked()))
attempt('int sub', lambda: (int(B(b'12')), float(B(b'1.5')), int(B(b'ff'), 16)))
attempt('from_bytes', lambda: (int.from_bytes(B(b'ab'), 'big'), int.from_bytes(Asked(), 'big'), int.from_bytes([1, 2], 'big')))
attempt('bytes of', lambda: (bytes(B(b'ab')), bytes(Asked()), bytearray(B(b'ab')), bytes(memoryview(b'ab')), type(bytes(B(b'ab'))).__name__))
attempt('eq', lambda: (B(b'ab') == bytearray(b'ab'), bytearray(b'ab') == B(b'ab'), memoryview(b'ab') == B(b'ab'), B(b'ab') == memoryview(b'ab')))
attempt('add', lambda: (B(b'ab') + bytearray(b'c'), bytearray(b'c') + B(b'ab'), B(b'ab') + memoryview(b'c'), type(B(b'ab') + b'c').__name__))
attempt('decode', lambda: (B(b'ab').decode(), B(b'ab').hex('-'), B(b'ab').upper(), type(B(b'ab').upper()).__name__))
attempt('from_bytes big', lambda: int.from_bytes([256], 'big'))
attempt('from_bytes neg', lambda: int.from_bytes([-1], 'big'))
attempt('from_bytes str', lambda: int.from_bytes('ab', 'big'))
attempt('from_bytes int', lambda: int.from_bytes(3, 'big'))
attempt('from_bytes none', lambda: int.from_bytes(None, 'big'))
attempt('from_bytes gen', lambda: int.from_bytes((n for n in (1, 2)), 'big'))
attempt('from_bytes view', lambda: (int.from_bytes(memoryview(b'\x01\x02'), 'big'), int.from_bytes(memoryview(b'\x01\x00\x02\x00')[::2], 'big'), int.from_bytes(bytearray(b'\x01\x02'), 'little', signed=True)))
attempt('in 256', lambda: 256 in b'a')
attempt('in -1', lambda: -1 in b'a')
attempt('in float', lambda: 1.0 in b'a')
attempt('contains none', lambda: b'a'.__contains__(None))
attempt('str contains', lambda: ('abc'.__contains__('b'), 5 in 'abc' if False else None))
attempt('str in int', lambda: 5 in 'abc')
attempt('str in bytes', lambda: b'a' in 'abc')
attempt('str in none', lambda: None in 'abc')

# A tuple of affixes is tried one at a time.
attempt('affix', lambda: (b'abc'.startswith((b'abc', None)), b'abc'.endswith((b'abc', None)), b'abc'.startswith((b'a', 1)), b'abc'.endswith((bytearray(b'c'), 'x'))))
attempt('affix reached', lambda: b'abc'.startswith((b'x', None)))
attempt('affix reached int', lambda: b'abc'.endswith((b'x', 1, b'c')))
attempt('affix places', lambda: (b'abc'.startswith(()), b'abc'.startswith((b'',)), b'abc'.startswith((b'b', b'c'), 1), b'abc'.endswith((b'a', b'b'), 0, 2)))
attempt('affix text', lambda: ('abc'.startswith(('abc', None)), 'abc'.endswith(('c', 1))))
attempt('affix text reached', lambda: 'abc'.startswith(('x', None)))
attempt('affix text int', lambda: 'abc'.endswith(5))


# bytes() of whole numbers of any kind, and of what is none.
class Whole:
    def __init__(self, n):
        self.n = n

    def __index__(self):
        return self.n


class NoWhole:
    def __index__(self):
        return 'x'


attempt('whole numbers', lambda: (int.from_bytes([True, False], 'big'), int.from_bytes((Whole(1), 2), 'big'), bytes([True, Whole(2)]), bytes(Whole(3)), bytes(True), bytes(0)))
attempt('no whole', lambda: int.from_bytes([NoWhole()], 'big'))
attempt('negative', lambda: bytes(-1))
attempt('values', lambda: (bytes([104, 105]), bytes((1, 2)), bytes(n for n in (7, 8)), bytes({5})))
for bad in (None, 2.5, ['a'], [1.0], [256], [-1], [None], len, 'ab'):
    attempt('bytes of %s' % type(bad).__name__, lambda: bytes(bad))


def raising():
    yield 1
    raise TypeError("'generator' object is not iterable")


attempt('bytes raising', lambda: bytes(raising()))
attempt('bytes text', lambda: (bytes('h\xe9', 'utf-8'), bytes('hi', encoding='ascii'), bytes('h\xe9', 'ascii', 'ignore')))
attempt('bytes encoding alone', lambda: bytes(b'hi', 'ascii'))
attempt('bytes errors alone', lambda: bytes(b'hi', errors='strict'))


# startswith and endswith take what to look for and where by position
# only, read where before they look, and find nothing, not even nothing,
# from after where they look to.
class Kept(int):
    def __int__(self):
        return 0


for subject, a, x, e in (('abc', 'a', 'x', ''), (b'abc', b'a', b'x', b''), (bytearray(b'abc'), b'a', b'x', b'')):
    kind = type(subject).__name__
    whole = bytes(subject) if kind == 'bytearray' else subject
    b, c, bc, ab = whole[1:2], whole[2:3], whole[1:3], whole[0:2]
    attempt(kind + ' nothing', lambda: (subject.startswith(e, 3), subject.startswith(e, 4), subject.endswith(e, 5), subject.startswith(e, 2, 1), subject.endswith(e, 2, 1), subject.endswith(e, 2, 2), subject.startswith((e,), 2, 1)))
    attempt(kind + ' from', lambda: (subject.startswith(b, 1), subject.startswith((x, b), 1), subject.startswith(bc, -2), subject.startswith(a, -9), subject.startswith(ab, 0, 1), subject.startswith(a, None, None)))
    attempt(kind + ' to', lambda: (subject.endswith(b, 0, 2), subject.endswith((x, ab), None, -1), subject.endswith(c, 0, 9), subject.endswith(e, 0, -9), subject.endswith((x, c), 1)))
    attempt(kind + ' whole numbers', lambda: (subject.startswith(b, Whole(1)), subject.endswith(b, Whole(0), Whole(2)), subject.startswith(b, Kept(1)), subject.startswith((x, b), True)))
    attempt(kind + ' far', lambda: (subject.startswith(e, 10 ** 30), subject.endswith(c, 0, 10 ** 30), subject.startswith(a, -10 ** 30)))
    attempt(kind + ' empty tuple', lambda: (subject.startswith(()), subject.startswith((), 1, 2)))
    for label, run in (
        ('from text', lambda: subject.startswith(a, 'x')),
        ('from text, tuple', lambda: subject.startswith((a,), 'x')),
        ('from text, empty tuple', lambda: subject.startswith((), 'x')),
        ('to float', lambda: subject.endswith(a, 0, 1.5)),
        ('to float, empty tuple', lambda: subject.endswith((), 0, 1.5)),
        ('from no whole', lambda: subject.startswith(a, NoWhole())),
        ('where before what', lambda: subject.startswith(5, 'x')),
        ('where before what, tuple', lambda: subject.startswith((5,), 'x')),
        ('named from', lambda: subject.startswith(a, start=1)),
        ('named to, tuple', lambda: subject.endswith((a,), end=1)),
        ('named what', lambda: subject.startswith(prefix=a)),
        ('none given', lambda: subject.startswith()),
        ('none given, end', lambda: subject.endswith()),
        ('four given', lambda: subject.endswith(a, 0, 1, 2)),
    ):
        attempt('%s %s' % (kind, label), run)


# What says which whole number it is is asked once, however it says it.
class Asked:
    def __init__(self):
        self.calls = 0

    @property
    def __index__(self):
        self.calls += 1
        return lambda: 97 + self.calls


def once(run):
    asked = Asked()
    return run(asked), asked.calls


attempt('asked once from', lambda: once(lambda n: ('a' * 200).startswith('a', n)))
attempt('asked once from, bytes', lambda: once(lambda n: (b'a' * 200).startswith(b'a', n)))
attempt('asked once to, bytearray', lambda: once(lambda n: bytearray(b'a' * 200).endswith(b'a', 0, n)))
attempt('asked once count', lambda: once(lambda n: len(bytes(n))))
attempt('asked once value', lambda: once(lambda n: bytes([n])))
attempt('asked once from_bytes', lambda: once(lambda n: int.from_bytes([n], 'big')))
attempt('asked once find', lambda: once(lambda n: b'abcabc'.find(n)))
attempt('asked once in', lambda: once(lambda n: n in b'abcabc'))
attempt('asked once %c', lambda: once(lambda n: b'%c' % n))

# A whole number, as an index is one, is one byte to the searches and to
# `in`; a buffer is looked for as bytes are.
b = b'abcabc'
attempt('find whole', lambda: (b.find(Whole(98)), b.rfind(Whole(98)), b.index(Kept(99)), b.rindex(Kept(99)), b.count(Whole(97)), b.find(True), b.count(Kept(1))))
attempt('find big', lambda: b.find(Whole(256)))
attempt('find negative', lambda: b.count(Whole(-1)))
attempt('find no whole', lambda: b.find(NoWhole()))
attempt('find float', lambda: b.find(98.0))
attempt('find none', lambda: b.index(None))
attempt('find missing', lambda: b.index(Whole(120)))
attempt('find missing bytes', lambda: b.rindex(b'x'))
attempt('in whole', lambda: (Whole(98) in b, Kept(99) in b, Whole(120) in b, True in b'\x01'))
attempt('in big', lambda: Whole(256) in b)
attempt('in negative', lambda: Whole(-1) in b)
attempt('in no whole', lambda: NoWhole() in b)
attempt('in float', lambda: 98.0 in b)
attempt('in view', lambda: (Whole(98) in memoryview(b), Kept(99) in memoryview(b)))

# BytesIO holds and is written what a buffer holds.
for value in (b'ab', bytearray(b'ab'), memoryview(b'ab'), B(b'ab'), array.array('B', [97, 98]), array.array('H', [1, 2]), None, 'ab', 5, [97], Asked(), memoryview(b'abcd')[::2]):
    attempt('BytesIO %s' % type(value).__name__, lambda: io.BytesIO(value).getvalue())
    attempt('write %s' % type(value).__name__, lambda: io.BytesIO().write(value))
b = io.BytesIO(bytearray(b'abc'))
b.seek(0, 2)
print(b.write(memoryview(b'de')), b.getvalue(), b.tell())
