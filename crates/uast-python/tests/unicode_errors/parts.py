# Unicode errors made by hand and raised by codecs: what each holds and says.
import codecs
e = UnicodeEncodeError('ascii', 'a\xe9€b', 1, 3, 'ordinal not in range(128)')
print(e.encoding, repr(e.object), e.start, e.end, e.reason, str(e))
d = UnicodeDecodeError('utf-8', b'a\xff', 1, 2, 'invalid start byte')
print(d.encoding, d.object, d.start, d.end, d.reason, str(d))
try:
    'x\xe9'.encode('ascii')
except UnicodeEncodeError as x:
    print(repr(x.object), x.start, x.end, x.reason)
for text, codec in [('x\xe9\xe9y\xe9', 'ascii'), ('€', 'latin-1'), ('a\U0001F600', 'ascii'), ('Ā', 'cp1252')]:
    try:
        text.encode(codec)
    except UnicodeEncodeError as x:
        print(x.encoding, x.start, x.end, x.reason, '|', x)
for data, codec in [(b'a\xff', 'utf-8'), (b'\xe2\x82', 'utf-8'), (b'\xc3(', 'utf-8'), (b'a\x80', 'ascii'), (b'\x81', 'cp1252'), (b'a', 'utf-16-le')]:
    try:
        data.decode(codec)
    except UnicodeDecodeError as x:
        print(x.encoding, x.object, x.start, x.end, x.reason, '|', x)
t = UnicodeTranslateError('ab€', 2, 3, 'no map')
print(t.object, t.start, t.end, t.reason, '|', t, '|', t.args)
print(UnicodeEncodeError('ascii', 'abc', 0, 3, 'r'), '|', UnicodeDecodeError('x', b'\x01', 0, 1, 'r'))
print(issubclass(UnicodeTranslateError, UnicodeError), UnicodeError('plain'))

# What a decode error is given to decode is kept as bytes as it was then.
buffer = bytearray(b'ab')
d = UnicodeDecodeError('utf-8', buffer, 0, 1, 'r')
buffer[0] = 0x7a
print(type(d.object).__name__, d.object)


# Another error holding the same names says its own message.
class Odd(ValueError):
    pass


o = Odd('plain message')
o.start, o.end, o.reason, o.object, o.encoding = 0, 1, 'r', 'x', 'ascii'
print(o, '|', ValueError('v'))


class Data(bytes):
    pass


data = Data(b'ab')
data.tag = 'kept'
kept = UnicodeDecodeError('utf-8', data, 0, 1, 'r')
print(kept.object is data, type(kept.object).__name__, kept.object.tag)
print(UnicodeDecodeError('utf8', Data(b'\xff'), 0, 1, 'r'))

# The parts are checked as CPython checks them; the error itself is no
# bytes to decode.
e = UnicodeDecodeError('utf8', b'x', 0, 1, 'r')
for call in (lambda: e.__init__('utf8', e, 0, 1, 'r'),
             lambda: UnicodeDecodeError('utf8', 3, 0, 1, 'r'),
             lambda: UnicodeDecodeError(1, b'x', 0, 1, 'r'),
             lambda: UnicodeDecodeError('u', b'x', 'a', 1, 'r'),
             lambda: UnicodeDecodeError('u', b'x', 0, 1, 2),
             lambda: UnicodeEncodeError('u', b'x', 0, 1, 'r'),
             lambda: UnicodeTranslateError(b'x', 0, 1, 'r')):
    try:
        call()
    except TypeError as x:
        print('TypeError', x)
print(e.object, e.start)

for make in (lambda: UnicodeTranslateError('t'), lambda: UnicodeDecodeError(),
             lambda: UnicodeEncodeError(*('a',) * 6), lambda: e.__init__('x')):
    try:
        make()
    except TypeError as x:
        print('TypeError', x)

# A refused re-init keeps the positions read before the refusal.
f = UnicodeDecodeError('u', b'xyz', 0, 1, 'r')
for given in [('utf8', b'abc', 2, 'bad', 'r'), ('utf8', b'abc', 2, 3, 4), ('utf8', 5, 1, 2, 'r')]:
    try:
        f.__init__(*given)
    except TypeError as x:
        print('TypeError', x, f.start, f.end, f.object, f.encoding)


class Held(ValueError):
    pass


h = Held()
h.encoding = 'keep'
ValueError.__init__(h)
print(h.encoding)
