"""codecs: opening files with an encoding, stream writers and readers, and
the byte-order marks."""

import builtins as _builtins

BOM_UTF8 = b'\xef\xbb\xbf'
BOM_UTF16_LE = b'\xff\xfe'
BOM_UTF16_BE = b'\xfe\xff'
BOM_UTF32_LE = b'\xff\xfe\x00\x00'
BOM_UTF32_BE = b'\x00\x00\xfe\xff'
BOM_LE = BOM_UTF16_LE
BOM_BE = BOM_UTF16_BE
BOM_UTF16 = BOM_UTF16_LE
BOM_UTF32 = BOM_UTF32_LE
BOM = BOM_UTF16


def encode(obj, encoding='utf-8', errors='strict'):
    return obj.encode(encoding, errors)


def decode(obj, encoding='utf-8', errors='strict'):
    return obj.decode(encoding, errors)


def open(filename, mode='r', encoding=None, errors='strict', buffering=-1):
    if encoding is None:
        return _builtins.open(filename, mode, buffering)
    mode = mode.replace('b', '').replace('U', '')
    return _builtins.open(filename, mode, encoding=encoding, errors=errors)


_CONTINUED = {'utf-16': 'utf-16-le', 'utf16': 'utf-16-le', 'utf-32': 'utf-32-le',
              'utf32': 'utf-32-le', 'utf-8-sig': 'utf-8', 'utf8-sig': 'utf-8'}


class CodecInfo(tuple):
    def __new__(cls, encode, decode, streamreader=None, streamwriter=None,
                incrementalencoder=None, incrementaldecoder=None, name=None):
        self = tuple.__new__(cls, (encode, decode, streamreader, streamwriter))
        return self


class StreamWriter:
    encoding = 'utf-8'

    def __init__(self, stream, errors='strict'):
        self.stream = stream
        self.errors = errors

    def write(self, data):
        self.stream.write(data.encode(self.encoding, self.errors))
        # A byte-order mark is written once, at the start.
        after = _CONTINUED.get(self.encoding.lower().replace('_', '-'))
        if after is not None:
            self.encoding = after

    def writelines(self, lines):
        self.write(''.join(lines))

    def __getattr__(self, name):
        return getattr(self.stream, name)

    def __enter__(self):
        return self

    def __exit__(self, *rest):
        self.stream.close()


class StreamReader:
    encoding = 'utf-8'

    def __init__(self, stream, errors='strict'):
        self.stream = stream
        self.errors = errors

    def read(self, size=-1):
        data = self.stream.read() if size < 0 else self.stream.read(size)
        return data.decode(self.encoding, self.errors)

    def readlines(self):
        return self.read().splitlines(True)

    def __iter__(self):
        return iter(self.readlines())

    def __getattr__(self, name):
        return getattr(self.stream, name)


def getwriter(encoding):
    class Writer(StreamWriter):
        pass
    Writer.encoding = encoding
    return Writer


def getreader(encoding):
    class Reader(StreamReader):
        pass
    Reader.encoding = encoding
    return Reader


def getencoder(encoding):
    return lambda obj, errors='strict': (obj.encode(encoding, errors), len(obj))


def getdecoder(encoding):
    return lambda obj, errors='strict': (obj.decode(encoding, errors), len(obj))


def lookup(encoding):
    name = encoding.lower().replace('_', '-')
    known = {'utf8': 'utf-8', 'utf-8': 'utf-8', 'latin-1': 'iso8859-1',
             'latin1': 'iso8859-1', 'iso-8859-1': 'iso8859-1',
             'ascii': 'ascii', 'us-ascii': 'ascii', 'utf-16': 'utf-16',
             'utf16': 'utf-16', 'utf-16-le': 'utf-16-le', 'utf-16le': 'utf-16-le',
             'utf-16-be': 'utf-16-be', 'utf-16be': 'utf-16-be',
             'utf-32': 'utf-32', 'utf32': 'utf-32', 'utf-32-le': 'utf-32-le',
             'utf-32le': 'utf-32-le', 'utf-32-be': 'utf-32-be', 'utf-32be': 'utf-32-be',
             'utf8-sig': 'utf-8-sig',
             'utf-8-sig': 'utf-8-sig', 'cp1252': 'cp1252',
             'windows-1252': 'cp1252', '1252': 'cp1252'}
    if name not in known:
        raise LookupError('unknown encoding: ' + encoding)
    info = CodecInfo(getencoder(encoding), getdecoder(encoding),
                     getreader(encoding), getwriter(encoding))
    info.name = known[name]
    return info


def escape_encode(data, errors=None):
    out = []
    for b in data:
        if b == 0x5c:
            out.append('\\\\')
        elif b == 0x27:
            out.append("\\'")
        elif b == 0x09:
            out.append('\\t')
        elif b == 0x0a:
            out.append('\\n')
        elif b == 0x0d:
            out.append('\\r')
        elif b < 0x20 or b >= 0x7f:
            out.append('\\x%02x' % b)
        else:
            out.append(chr(b))
    return (''.join(out).encode('ascii'), len(data))


def escape_decode(data, errors=None):
    if isinstance(data, str):
        data = data.encode('latin-1')
    out = []
    i = 0
    simple = {ord('n'): 10, ord('t'): 9, ord('r'): 13, ord('\\'): 92,
              ord("'"): 39, ord('"'): 34, ord('a'): 7, ord('b'): 8,
              ord('f'): 12, ord('v'): 11, ord('0'): 0}
    while i < len(data):
        b = data[i]
        if b == 92 and i + 1 < len(data):
            n = data[i + 1]
            if n == ord('x') and i + 3 < len(data) + 1:
                out.append(int(bytes(data[i + 2:i + 4]).decode('ascii'), 16))
                i += 4
                continue
            if n in simple:
                out.append(simple[n])
                i += 2
                continue
            out.append(b)
            i += 1
            continue
        out.append(b)
        i += 1
    return (bytes(out), len(data))


def register(search_function):
    pass


def register_error(name, handler):
    pass


def lookup_error(name):
    raise LookupError('unknown error handler name ' + name)
