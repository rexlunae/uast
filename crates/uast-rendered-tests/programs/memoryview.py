# memoryview: a view of the bytes another object holds.
import base64
import binascii
import copy
import gzip
import hashlib
import io
import os
import pathlib
import pickle
import shutil
import struct
import sys
import tempfile
import zlib


def attempt(what, f):
    try:
        print(what, f())
    except Exception as e:
        # Where an object is in memory is no part of what is said.
        said = str(e)
        at = said.find(' at 0x')
        if at >= 0:
            said = said[:at] + said[said.index('>', at):]
        print(what, type(e).__name__, said)

v = memoryview(b'abcdef')
print(len(v), v[0], v[-1], bytes(v), v.tobytes(), v.tolist())
print(v.nbytes, v.readonly, v.format, v.itemsize, v.ndim, v.shape, v.strides, v.obj)
print(v.contiguous, v.c_contiguous, v.f_contiguous, v.suboffsets)
print(bytes(v[1:4]), bytes(v[::2]), bytes(v[::-1]), bytes(v[4:1:-1]), len(v[10:]), v[1:4][1])
print(v == b'abcdef', v == bytearray(b'abcdef'), v == memoryview(b'abcdef'), v != b'abc', v == 'abcdef', v == 5)
print(v[1:3] == b'bc', b'bc' == v[1:3], v[::2] == b'ace')
print(list(v), [x for x in v[:2]], 98 in v, 0 in v, b'b' in v if False else None)
print(v.hex(), v.hex(':'), v[1:3].hex())
print(hash(v) == hash(b'abcdef'), isinstance(v, memoryview), type(v).__name__)
print(bool(v), bool(memoryview(b'')), repr(v)[:11])
attempt('index', lambda: v[6])
attempt('index', lambda: v[-7])
attempt('key', lambda: v['a'])
attempt('assign', lambda: v.__setitem__(0, 1))
attempt('str', lambda: memoryview('abc'))
attempt('int', lambda: memoryview(5))
attempt('list', lambda: memoryview([1, 2]))
attempt('none', lambda: memoryview())
attempt('two', lambda: memoryview(b'a', b'b'))

# A view of a bytearray changes it, and sees it change.
b = bytearray(b'hello world')
w = memoryview(b)
print(w.readonly, w.obj is b, bytes(w[6:]))
w[0] = 72
w[6:11] = b'WORLD'
print(b, bytes(w))
part = w[6:]
part[0] = 119
part[1:3] = b'oR'
print(b, bytes(part), part.obj is b)
b[1] = 69
print(bytes(w[:2]))
w[::2] = b'......'
print(b)
attempt('short', lambda: w.__setitem__(slice(0, 2), b'abc'))
attempt('big', lambda: w.__setitem__(0, 256))
attempt('kind', lambda: w.__setitem__(0, 'a'))
attempt('kind', lambda: w.__setitem__(slice(0, 1), 'a'))
attempt('del', lambda: w.__delitem__(0))
attempt('hash', lambda: hash(w))
print(bytes(memoryview(w)[1:3]), memoryview(w).obj is b, memoryview(v[1:]).obj)

# Released, it is done with.
with memoryview(b'xyz') as m:
    print(bytes(m), len(m))
attempt('released', lambda: m[0])
attempt('released', lambda: len(m))
attempt('released', lambda: bytes(m))
attempt('released', lambda: m.tobytes())
attempt('released', lambda: m.nbytes)
attempt('released', lambda: m[0:1])
attempt('released', lambda: m.obj)
m.release()
print(repr(m)[:20])
r = memoryview(b'q')
r.release()
attempt('with', lambda: r.__enter__())

# Cast to bytes is itself.
c = memoryview(bytearray(b'1234'))
with c.cast('B') as bytes_view:
    bytes_view[:2] = b'ab'
    print(bytes(bytes_view), bytes(c), bytes_view.format, c.cast('b').format, c.cast('c').format)
print(c.cast('B').tolist(), c.cast('b').tolist(), c.cast('c').tolist())
print(c.toreadonly().readonly, c.readonly)
attempt('readonly', lambda: c.toreadonly().__setitem__(0, 1))

# Where bytes are taken.
print(bytes(v), bytearray(v), b''.join([v, v[:1]]), b'-'.join([v[:1], v[1:2]]))
print(hashlib.sha1(v).hexdigest(), hashlib.md5(v[1:]).hexdigest())
print(struct.unpack('<H', v[:2]), struct.unpack_from('<H', v, 2), int.from_bytes(v[:2], 'big'))
print(base64.b64encode(v), base64.b16encode(v[:2]), base64.b64decode(memoryview(b'YWJj')))
print(io.BytesIO(v).read(), b'abcdef'.startswith(v[:2]) if False else None, bytes(v).decode())
print(str(v[:3], 'ascii'), v[:3].tobytes().decode(), b'xx' + v[:2], bytearray(b'xx') + v[:2])
d = tempfile.mkdtemp()
p = pathlib.Path(d) / 'view.bin'
print(p.write_bytes(v), p.read_bytes(), p.write_bytes(bytearray(b'12')), p.read_bytes())
attempt('text', lambda: p.write_bytes('text'))
with open(p, 'wb') as f:
    print(f.write(v[1:3]), f.write(w[:2]))
    f.writelines([v[:1], v[5:]])
with open(p, 'rb') as f:
    print(f.read())
with gzip.open(os.path.join(d, 'z.gz'), 'wb') as f:
    print(f.write(v), f.write(memoryview(b'gh')))
with gzip.open(os.path.join(d, 'z.gz'), 'rb') as f:
    print(f.read())
out = io.BytesIO()
out.write(v[:3])
out.write(w[:1])
print(out.getvalue())
shutil.rmtree(d)

# Joined, compared and read with other things.
v = memoryview(b'abcdef')
w = memoryview(bytearray(b'abcdef'))
attempt('view+bytes', lambda: v + b'x')
attempt('bytes+view', lambda: b'x' + v)
attempt('bytearray+view', lambda: bytearray(b'x') + v)
attempt('view+view', lambda: v + v)
attempt('str+view', lambda: 'x' + v)
attempt('list+view', lambda: [1] + v)
attempt('view*2', lambda: v * 2)
attempt('iadd', lambda: bytearray(b'x').__iadd__(v))
ba = bytearray(b'12')
ba += v[:2]
ba.extend(v[2:4])
ba[0:1] = v[4:]
print(ba)
attempt('less', lambda: v < v)
attempt('less', lambda: v < b'x')
attempt('bytes less', lambda: b'x' < v)
print(v == v, v != v, v == w, w == v, v[:3] == w[:3], v[:3] == w[1:4], v == [97], v != 5)
print(b'%s|%b' % (v[:2], v[2:4]), b'-'.join((v[:1], w[:1], b'z', bytearray(b'q'))))
print(bytes(v).startswith(b'ab'), b'cd' in bytes(v), v[2:4] in [b'cd'], b'cd' in [v[2:4]])
print(sorted([v[2:3], v[0:1]], key=bytes) == [b'a', b'c'], {v: 1}[b'abcdef'], {b'abcdef': 2}[v])
print(max(v), min(v), sum(v), any(v), all(v), list(reversed(v)), list(enumerate(v[:2])), tuple(v[:2]))
print(v.tolist() == list(b'abcdef'), v[::-2].tolist(), v[1:5:3].tobytes(), v[5:0:-2].tobytes(), v[::2][::-1].tobytes(), v[1:][1:][1:].tobytes())
print(len(v[::2]), len(v[::-1]), len(v[3:1]), v[::2].nbytes, v[::2].shape, v[::2].strides, v[::-1].strides, v[::2].contiguous, v[2:4].contiguous)
attempt('step', lambda: v[::0])
attempt('float', lambda: v[1.0])
attempt('none', lambda: v[None])
attempt('tuple', lambda: v[0, 1])
print(int.from_bytes(v[:2], 'little'), struct.unpack('>I', v[:4]), struct.calcsize('>I'), binascii.hexlify(v[:3]), zlib.crc32(v), binascii.crc32(v[:2]))
print(zlib.decompress(zlib.compress(v)) == b'abcdef', zlib.decompress(memoryview(zlib.compress(b'xyz'))))
print(bytes(v).decode('ascii'), str(v, 'ascii'), str(v[1:3], 'utf-8', 'strict'), bytes(v[:2]).hex(), bytearray(v[:2]).hex('-'))
attempt('decode', lambda: v.decode())
attempt('upper', lambda: v.upper())
attempt('str', lambda: str(v)[:11])
attempt('format', lambda: format(v)[:11])
attempt('int', lambda: int(v))
attempt('iter-next', lambda: next(iter(v)))
attempt('index-method', lambda: v.index(98))
attempt('count-method', lambda: v.count(98))
# Written through.
w[0] = ord('A')
w[-1] = 70
w[1:3] = memoryview(b'BC')
w[3:5] = bytearray(b'DE')
print(bytes(w), w.obj)
attempt('range', lambda: w.__setitem__(0, -1))
attempt('float', lambda: w.__setitem__(0, 1.5))
attempt('bool', lambda: w.__setitem__(0, True) or w[0])
attempt('none', lambda: w.__setitem__(0, None))
attempt('bytes', lambda: w.__setitem__(0, b'a'))
attempt('long', lambda: w.__setitem__(slice(0, 3), b'ab'))
attempt('list', lambda: w.__setitem__(slice(0, 2), [1, 2]))
attempt('readonly slice', lambda: v.__setitem__(slice(0, 1), b'a'))
attempt('del slice', lambda: w.__delitem__(slice(0, 1)))
attempt('out', lambda: w.__setitem__(9, 1))
r = w.toreadonly()
attempt('readonly', lambda: r.__setitem__(0, 1))
print(r.readonly, w.readonly, r.obj is w.obj, r == w)
attempt('hash of a view of a bytearray', lambda: hash(r))
attempt('hash of a slice', lambda: hash(v[1:3]) == hash(b'bc'))
# To files.
d = tempfile.mkdtemp()
p = os.path.join(d, 'f.bin')
with open(p, 'wb') as f:
    print(f.write(v), f.write(w[:2]), f.write(v[2:4]))
with open(p, 'rb') as f:
    print(f.read())
with open(p, 'w') as f:
    attempt('text', lambda: f.write(v))
with open(p, 'w') as f:
    for bad in (b'x', bytearray(b'x'), 5, None, ['x']):
        attempt('text ' + type(bad).__name__, lambda: f.write(bad))
with open(p, 'wb') as f:
    for bad in ('x', 5, None, ['x'], 2.5):
        attempt('binary ' + type(bad).__name__, lambda: f.write(bad))
for value in (bytearray(b'12'), memoryview(b' 34 '), b'5', bytearray(b'x'), memoryview(b'')):
    attempt('int', lambda: int(value))
    attempt('float', lambda: float(value))
attempt('int base', lambda: int(memoryview(b'ff'), 16))
b = io.BytesIO()
print(b.write(v[:2]), b.write(w[2:]), b.getvalue(), io.BytesIO(v[1:3]).getvalue())
print(bytes(b.getbuffer()[:2]) if hasattr(b, 'getbuffer') else None)
sys.stdout.flush()
sys.stdout.buffer.write(v[:3])
sys.stdout.buffer.write(b'\n')
sys.stdout.buffer.write(v[3:])
sys.stdout.buffer.write(b'\n')
sys.stdout.buffer.flush()
print(memoryview.__name__, type(v) is memoryview, memoryview(v) is v, memoryview(v) == v, isinstance(v, (bytes, bytearray)))
shutil.rmtree(d)

# A view that steps over bytes is no one run of them.
v = memoryview(b'abcdef')
s = v[::2]
print(s.contiguous, v[::-1].contiguous, v[:1][::2].contiguous, memoryview(b'')[::2].contiguous, memoryview(b'a')[::-1].contiguous, v[2:4].contiguous, v[::1].contiguous)
print(memoryview(b'')[::2].strides, memoryview(b'a')[::-1].strides, v[:1][::2].strides, v[::2][::2].strides, v[::-1][::-1].strides, v[::-1][::-1].contiguous)
attempt('bytes', lambda: bytes(s))
attempt('bytearray', lambda: bytearray(s))
attempt('tobytes', lambda: s.tobytes())
attempt('list', lambda: list(s))
attempt('join', lambda: b''.join([s]))
attempt('add', lambda: b'x' + s)
attempt('setslice', lambda: bytearray(b'xyz').__setitem__(slice(0, 1), s))
attempt('eq', lambda: s == b'ace')
attempt('beq', lambda: b'ace' == s)
attempt('in', lambda: s in b'xacex')
attempt('sha1', lambda: hashlib.sha1(s).hexdigest())
attempt('update', lambda: hashlib.md5().update(s))
attempt('unpack', lambda: struct.unpack('<H', s[:2]))
attempt('crc', lambda: zlib.crc32(s))
attempt('compress', lambda: len(zlib.compress(s)))
attempt('hexlify', lambda: binascii.hexlify(s))
attempt('b64', lambda: base64.b64encode(s))
attempt('bytesio', lambda: io.BytesIO(s).getvalue())
attempt('bytesio write', lambda: io.BytesIO().write(s))
attempt('format', lambda: b'%s' % s)
attempt('formatb', lambda: b'%b' % (s,))
attempt('str', lambda: str(s, 'ascii'))
attempt('decode', lambda: bytes(s).decode())
attempt('from_bytes', lambda: int.from_bytes(s, 'big'))
attempt('int', lambda: int(memoryview(b'1 2')[::2]))
attempt('startswith', lambda: b'ace'.startswith(s))
attempt('find', lambda: b'xace'.find(s))
attempt('replace', lambda: b'xace'.replace(s, b'-'))
attempt('split', lambda: b'xacey'.split(s))
attempt('strip', lambda: b'acexca'.strip(s))
attempt('pickle', lambda: len(pickle.dumps(s)))
attempt('hash', lambda: hash(s) == hash(b'ace'))
attempt('empty strided', lambda: hashlib.sha1(memoryview(b'')[::2]).hexdigest()[:6])
attempt('one strided', lambda: hashlib.sha1(memoryview(b'a')[::2]).hexdigest()[:6])
attempt('reversed twice', lambda: hashlib.sha1(v[::-1][::-1]).hexdigest()[:6])
attempt('cast', lambda: s.cast('B'))
attempt('view of view', lambda: bytes(memoryview(s)))
d = tempfile.mkdtemp()
with open(os.path.join(d, 'x'), 'wb') as f:
    attempt('write', lambda: f.write(s))
    attempt('writelines', lambda: f.writelines([s]))
    attempt('write one', lambda: f.write(memoryview(b'a')[::2]))
shutil.rmtree(d)

# Views of other formats: equal when their items are, and set only from
# items of the same kind.
class Whole:
    def __init__(self, n):
        self.n = n

    def __index__(self):
        return self.n


class NoWhole:
    def __index__(self):
        return 'x'


u = memoryview(b'\xff')
s = u.cast('b')
c = memoryview(b'a').cast('c')
attempt('signed and unsigned', lambda: (s == u, u == s, s != u, s == s, s == memoryview(b'\xff').cast('b')))
attempt('signed and bytes', lambda: (s == b'\xff', b'\xff' == s, s == bytearray(b'\xff')))
attempt('small signed', lambda: (memoryview(b'\x05').cast('b') == memoryview(b'\x05'), memoryview(b'\x05').cast('b') == b'\x05', memoryview(b'\x05\xff').cast('b') == b'\x05\xff'))
attempt('characters', lambda: (c == b'a', c == memoryview(b'a'), c == c, c == memoryview(b'a').cast('c'), c == memoryview(b'b').cast('c'), c.tolist()))
attempt('as keys', lambda: len({memoryview(b'\x05').cast('b'): 1, memoryview(b'\x05'): 2}))
attempt('hashes', lambda: (hash(memoryview(b'a').cast('B')) == hash(b'a'), hash(memoryview(b'\x05').cast('b')) == hash(b'\x05'), hash(c) == hash(b'a')))
attempt('items in', lambda: (s in [u], u in [s], -1 in s, 255 in s, 255 in u, b'a' in c, 97 in c))


def assign(cast_to, source):
    b = bytearray(b'ab')
    v = memoryview(b).cast(cast_to) if cast_to else memoryview(b)
    try:
        v[:] = source
    except Exception as e:
        return (type(e).__name__, str(e), bytes(b))
    return bytes(b)


attempt('b from bytes', lambda: assign('b', b'xy'))
attempt('b from signed', lambda: assign('b', memoryview(b'xy').cast('b')))
attempt('b from bytearray', lambda: assign('b', bytearray(b'xy')))
attempt('c from bytes', lambda: assign('c', b'xy'))
attempt('c from c', lambda: assign('c', memoryview(b'xy').cast('c')))
attempt('B from signed', lambda: assign('', memoryview(b'xy').cast('b')))
attempt('B from c', lambda: assign('B', memoryview(b'xy').cast('c')))
attempt('B from B', lambda: assign('B', memoryview(b'xy')))
attempt('B from list', lambda: assign('B', [1, 2]))
attempt('B from str', lambda: assign('B', 'xy'))


def overlap():
    b = bytearray(b'abcdef')
    v = memoryview(b)
    v[1:5] = v[0:4]
    return bytes(b)


attempt('overlap', overlap)


# Iterating reads the view as it is when each item is asked for.
def iterate():
    b = bytearray(b'ab')
    v = memoryview(b)
    it = iter(v)
    first = next(it)
    b[1] = 99
    return first, next(it), list(it)


def iterate_released():
    v = memoryview(bytearray(b'ab'))
    it = iter(v)
    first = next(it)
    v.release()
    try:
        return first, next(it)
    except Exception as e:
        return first, type(e).__name__, str(e)


def iterate_set():
    v = memoryview(bytearray(b'ab'))
    it = iter(v)
    v[0] = 122
    return next(it)


attempt('iterate', iterate)
attempt('iterate released', iterate_released)
attempt('iterate set', iterate_set)
attempt('iterator', lambda: (type(iter(memoryview(b'a'))).__name__, list(iter(iter(memoryview(b'ab')))), list(iter(memoryview(b'ab').cast('c'))), list(reversed(memoryview(b'ab')))))


# A class deriving from bytes or bytearray is read past what it says of
# its length and items.
class Zero(bytes):
    def __len__(self):
        return 0

    def __getitem__(self, at):
        return 120

    def __bytes__(self):
        return b'no'


class ZeroArray(bytearray):
    def __len__(self):
        return 0

    def __getitem__(self, at):
        return 120

    def __setitem__(self, at, value):
        raise RuntimeError('set')

    def __bytes__(self):
        return b'no'


def overridden(source):
    v = memoryview(source)
    return len(v), v[0], bytes(v), v.tolist(), v[1:].tobytes(), v.obj is source, v == b'ab', list(v)


def overridden_set():
    b = ZeroArray(b'ab')
    v = memoryview(b)
    v[0] = 65
    v[1:] = b'B'
    return v.tobytes(), memoryview(b).tolist()


attempt('bytes subclass', lambda: overridden(Zero(b'ab')))
attempt('bytearray subclass', lambda: overridden(ZeroArray(b'ab')))
attempt('bytearray subclass set', overridden_set)

# Indices and items by __index__.
v = memoryview(b'ab')
attempt('index', lambda: (v[Whole(1)], v[(Whole(1),)], v[Whole(-1)], v[True], v[(True,)]))
attempt('index out', lambda: v[Whole(5)])
attempt('index no whole', lambda: v[NoWhole()])
attempt('index two', lambda: v[(Whole(0), 1)])
attempt('index text', lambda: v[('a',)])


def set_by_index():
    b = bytearray(b'ab')
    w = memoryview(b)
    w[Whole(0)] = Whole(65)
    w[1] = True
    w.cast('b')[1] = Whole(-2)
    return bytes(b)


attempt('set by index', set_by_index)
attempt('set no whole', lambda: memoryview(bytearray(b'a')).__setitem__(0, NoWhole()))
attempt('set float', lambda: memoryview(bytearray(b'a')).__setitem__(0, 1.5))
attempt('set big', lambda: memoryview(bytearray(b'a')).__setitem__(0, Whole(256)))


# An object of a class deriving from int is the int it keeps, whatever
# the class makes of int() of it and of its __index__.
class Kept(int):
    def __int__(self):
        return 0

    def __index__(self):
        return 0


attempt('index kept', lambda: (v[Kept(1)], v[(Kept(1),)], v[Kept(-1)], v[Kept(0):Kept(1)].tobytes()))
attempt('index kept out', lambda: v[Kept(2)])
attempt('slice whole', lambda: (v[Whole(0):Whole(1)].tobytes(), v[::Whole(-1)].tobytes(), slice(Whole(0), Kept(2), True).indices(5)))
attempt('slice text', lambda: v['a':])
attempt('slice no whole', lambda: v[:NoWhole()])


def set_kept():
    b = bytearray(b'abc')
    w = memoryview(b)
    w[Kept(1)] = Kept(67)
    w.cast('b')[Kept(2)] = Kept(-1)
    return bytes(b)


attempt('set kept', set_kept)
attempt('set kept big', lambda: memoryview(bytearray(b'a')).__setitem__(0, Kept(256)))


# A slice's bounds are asked which numbers they are in CPython's order,
# the step first, each once, and none after a step of zero.
class Counter:
    def __init__(self, n=0):
        self.n = n

    def __index__(self):
        self.n += 1
        return self.n


class Asked:
    def __init__(self):
        self.calls = 0

    @property
    def __index__(self):
        self.calls += 1
        return lambda: self.calls


def once(run):
    asked = Asked()
    return run(asked), asked.calls


def counted(start, run):
    counter = Counter(start)
    try:
        said = run(counter)
    except Exception as e:
        said = '%s %s' % (type(e).__name__, e)
    return said, counter.n


print('order', counted(0, lambda c: slice(c, None, c).indices(5)), counted(0, lambda c: slice(c, c, c).indices(9)))
print('order view', counted(0, lambda c: memoryview(b'abcde')[c::c].tobytes()), counted(0, lambda c: memoryview(b'abcdefghi')[c:c:c].tobytes()))
print('zero step', counted(-1, lambda c: slice(c, c, c).indices(5)), counted(0, lambda c: slice(c, c, 0).indices(5)), counted(-1, lambda c: memoryview(b'abc')[c:c:c]))
print('no bound', counted(0, lambda c: slice('a', c, c).indices(5)), counted(0, lambda c: slice(c, 'a', c).indices(5)), counted(0, lambda c: slice(c, c, 'a').indices(5)))
attempt('asked once', lambda: (once(lambda n: slice(n, None).indices(5)), once(lambda n: memoryview(b'abc')[n:].tobytes()), once(lambda n: memoryview(b'abc')[n])))
attempt('asked once set', lambda: once(lambda n: (lambda b: (memoryview(b).__setitem__(0, n), bytes(b))[1])(bytearray(b'a'))))
attempt('indices', lambda: (slice(1).indices(True), slice(None, None, -1).indices(3), slice(-9, 9).indices(4), slice(5, 1, -2).indices(6), slice(None).indices(Whole(5))))
attempt('indices negative', lambda: slice(1).indices(-1))
attempt('indices text', lambda: slice(1).indices('a'))
attempt('indices none', lambda: slice(1).indices())

# The error a view raises, and the other plain ones of its kind.
for cls in (BufferError, ReferenceError, SystemError, StopAsyncIteration, EncodingWarning, PythonFinalizationError):
    try:
        raise cls('said', 2)
    except Exception as e:
        print(type(e).__name__, e, e.args, repr(e), [c.__name__ for c in cls.__mro__ if c is not object], cls.__module__, cls.__qualname__)
    print(issubclass(cls, Exception), cls('x') == cls('x'), str(cls()), repr(cls()), pickle.loads(pickle.dumps(cls('p'))).args, copy.copy(cls('c')).args)
    class Mine(cls):
        pass
    try:
        raise Mine('mine')
    except cls as e:
        print(type(e).__name__, isinstance(e, cls))
