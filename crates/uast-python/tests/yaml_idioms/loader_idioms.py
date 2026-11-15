import codecs, inspect, types


def t(name, f):
    try:
        print(name, f())
    except Exception as e:
        print(name, 'RAISED', type(e).__name__, e)


# A constructor that gives its value first and fills it in afterwards is
# a generator, and is told from a plain value by its type.
def construct_map(node):
    data = {}
    yield data
    data.update(node)


def construct_seq(node):
    data = []
    yield data
    data.extend(node)


def construct_scalar(node):
    return str(node)


pending = []


def construct(constructor, node, deep):
    data = constructor(node)
    if isinstance(data, types.GeneratorType):
        generator = data
        data = next(generator)
        if deep:
            for dummy in generator:
                pass
        else:
            pending.append(generator)
    return data


a = construct(construct_map, {'k': 1}, False)
b = construct(construct_seq, [1, 2], True)
c = construct(construct_scalar, 3, False)
print(a, b, c, len(pending))
while pending:
    for generator in pending[:]:
        pending.remove(generator)
        for dummy in generator:
            pass
print(a, b, c)

made = construct_map({})
expression = (n for n in range(3))
print(isinstance(made, types.GeneratorType), isinstance(expression, types.GeneratorType),
      isinstance(construct_map, types.GeneratorType), isinstance([1], types.GeneratorType),
      isinstance(iter([1]), types.GeneratorType), isinstance(made, (int, types.GeneratorType)))
print(type(made) is types.GeneratorType, type(made).__name__, type(expression) is type(made),
      inspect.isgenerator(made), inspect.isgenerator(construct_map), inspect.isgenerator(range(3)))
print(isinstance(construct_map, types.FunctionType), isinstance(made, types.FunctionType))

# The decode functions a reader takes a chunk at a time with: the text and
# how many bytes it took, a character cut off at the end waiting unless
# the chunk is the last.
t('utf8', lambda: codecs.utf_8_decode(b'caf\xc3\xa9 ok', 'strict', True))
t('utf8 cut', lambda: (codecs.utf_8_decode(b'caf\xc3', 'strict', False), codecs.utf_8_decode(b'caf\xc3'),
                       codecs.utf_8_decode(b'\xf0\x9f\x98', 'strict', False), codecs.utf_8_decode(b'')))
t('utf8 replace', lambda: codecs.utf_8_decode(b'ab\xffcd', 'replace', True))


def raised_type(f):
    try:
        return f()
    except TypeError:
        return 'TypeError'


def raised(f):
    try:
        return f()
    except UnicodeError as e:
        return type(e).__name__


# At the end a character cut off is an error, as a wrong byte is.
t('errors', lambda: (raised(lambda: codecs.utf_8_decode(b'caf\xc3', 'strict', True)),
                     raised(lambda: codecs.utf_8_decode(b'ab\xffcd', 'strict', False)),
                     raised(lambda: codecs.ascii_decode(b'caf\xe9')), raised(lambda: codecs.ascii_encode('caf\xe9'))))
t('utf16le', lambda: (codecs.utf_16_le_decode(b'a\x00b\x00', 'strict', True), codecs.utf_16_le_decode(b'a\x00b', 'strict', False),
                      codecs.utf_16_le_decode(b'a\x00=\xd8', 'strict', False)))
t('utf16be', lambda: (codecs.utf_16_be_decode(b'\x00a\x00b', 'strict', True), codecs.utf_16_be_decode(b'\x00a\x00')))
t('utf32', lambda: (codecs.utf_32_le_decode(b'a\x00\x00\x00b\x00', 'strict', False), codecs.utf_32_be_decode(b'\x00\x00\x00a')))
t('ascii', lambda: (codecs.ascii_decode(b'abc'), codecs.latin_1_decode(b'caf\xe9')))
t('encode', lambda: (codecs.utf_8_encode('caf\xe9'), codecs.utf_16_le_encode('ab'), codecs.utf_16_be_encode('ab'),
                     codecs.ascii_encode('abc'), codecs.latin_1_encode('caf\xe9'), codecs.utf_32_le_encode('a')))
t('bytearray', lambda: codecs.utf_8_decode(bytearray(b'abc')))


# An array holds bytes, and so does an object of a class deriving from
# one, from bytes or from bytearray.
import array


class SampleArray(array.array):
    pass


class SampleBytes(bytes):
    pass


class SampleBytearray(bytearray):
    pass


t('array', lambda: codecs.utf_8_decode(array.array('B', [97, 98, 99])))
t('array subclass', lambda: codecs.utf_8_decode(SampleArray('B', [97, 98, 99])))
t('array of shorts', lambda: codecs.utf_16_le_decode(array.array('H', [97, 98])))
t('array subclass, latin-1', lambda: codecs.latin_1_decode(SampleArray('B', [99, 233])))
t('bytes subclass', lambda: codecs.utf_8_decode(SampleBytes(b'abc')))
t('bytearray subclass', lambda: codecs.ascii_decode(SampleBytearray(b'abc')))

# Only an object that holds bytes is decoded.
for value in (3, [97, 98], 'abc', None, (97,)):
    t('not bytes %s' % type(value).__name__, lambda: codecs.utf_8_decode(value))
t('not bytes, utf16', lambda: codecs.utf_16_le_decode([97, 0]))
t('not text', lambda: raised_type(lambda: codecs.utf_8_encode(b'abc')))

# While more is to come, only bytes that more bytes could finish wait:
# a lead byte that begins nothing, an overlong or out-of-range start and
# a broken continuation are errors at once.
for data in (b'\xc0', b'\xc1', b'\xf5', b'\xff', b'\x80', b'a\x80\x80\x80', b'\xe0\x80', b'\xe0\xa0', b'\xed\xa0',
             b'\xed\x9f', b'\xf0\x80', b'\xf0\x90', b'\xf0\x90\x80', b'\xf4\x90', b'\xf4\x8f\xbf', b'\xc3',
             b'\xc3(', b'\xe2\x82', b'\xe2(', b'ok\xe2\x82\xac', b'\xf0\x9f\x98\x80', b'\xf0\x9f(\x80'):
    shown = []
    for errors in ('strict', 'replace', 'ignore'):
        for final in (False, True):
            try:
                shown.append(codecs.utf_8_decode(data, errors, final))
            except UnicodeDecodeError:
                shown.append('error')
    print(data, shown)


# A reader that works out the encoding of what it is given and decodes it
# as it goes.
class Reader:
    def __init__(self, stream):
        self.stream = stream
        self.raw = None
        self.eof = False
        self.buffer = ''
        self.pulled = 0
        while not self.eof and (self.raw is None or len(self.raw) < 2):
            self.pull()
        if self.raw.startswith(codecs.BOM_UTF16_LE):
            self.decode, self.encoding = codecs.utf_16_le_decode, 'utf-16-le'
        elif self.raw.startswith(codecs.BOM_UTF16_BE):
            self.decode, self.encoding = codecs.utf_16_be_decode, 'utf-16-be'
        else:
            self.decode, self.encoding = codecs.utf_8_decode, 'utf-8'

    def pull(self, size=3):
        data = self.stream.read(size)
        self.raw = data if self.raw is None else self.raw + data
        self.pulled += 1
        if not data:
            self.eof = True

    def text(self):
        while True:
            if not self.eof:
                self.pull()
            data, converted = self.decode(self.raw, 'strict', self.eof)
            self.buffer += data
            self.raw = self.raw[converted:]
            if self.eof:
                return self.buffer


class Chunks:
    def __init__(self, data):
        self.data = data

    def read(self, size):
        chunk, self.data = self.data[:size], self.data[size:]
        return chunk


for data in ('caf\xe9: [ , \U0001F600]\n'.encode('utf-8'), '﻿k\xe9y: \U0001F600'.encode('utf-16-le'),
             '﻿k\xe9y: \U0001F600'.encode('utf-16-be'), b''):
    reader = Reader(Chunks(data))
    text = reader.text()
    print(reader.encoding, [hex(ord(ch)) for ch in text], reader.pulled)
