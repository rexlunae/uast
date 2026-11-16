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
    # The file is read and written as it is, its line endings unchanged.
    return _builtins.open(filename, mode, encoding=encoding, errors=errors, newline='')


_CONTINUED = {'utf-16': 'utf-16-le', 'utf16': 'utf-16-le', 'utf-32': 'utf-32-le',
              'utf32': 'utf-32-le', 'utf-8-sig': 'utf-8', 'utf8-sig': 'utf-8'}


class CodecInfo(tuple):
    def __new__(cls, encode, decode, streamreader=None, streamwriter=None,
                incrementalencoder=None, incrementaldecoder=None, name=None):
        self = tuple.__new__(cls, (encode, decode, streamreader, streamwriter))
        self.encode = encode
        self.decode = decode
        self.streamreader = streamreader
        self.streamwriter = streamwriter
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
        # Bytes read that do not yet make a whole character, and
        # characters decoded that a read has not yet given.
        self._bytes = b''
        self._chars = ''

    def read(self, size=-1, chars=-1):
        # A size alone gives at most that many characters, as CPython's
        # does.
        if chars < 0 and size >= 0:
            chars = size
        while True:
            if chars >= 0 and len(self._chars) >= chars:
                break
            new = self.stream.read() if size < 0 else self.stream.read(size)
            data = self._bytes + new
            if not data:
                break
            whole, rest = _whole_characters(self.encoding, data) if new else (data, b'')
            if whole:
                self._chars += whole.decode(self.encoding, self.errors)
                self.encoding = _after_mark(self.encoding, whole)
            self._bytes = rest
            if not new:
                break
        if chars < 0:
            result, self._chars = self._chars, ''
        else:
            result, self._chars = self._chars[:chars], self._chars[chars:]
        return result

    def readlines(self):
        return self.read().splitlines(True)

    def reset(self):
        """Forgets what was read and not yet given, and looks for a
        byte-order mark again, as after opening."""
        self._bytes = b''
        self._chars = ''
        self.encoding = type(self).encoding

    def seek(self, offset, whence=0):
        self.stream.seek(offset, whence)
        self.reset()

    def __iter__(self):
        return iter(self.readlines())

    def __getattr__(self, name):
        return getattr(self.stream, name)


def _whole_characters(encoding, data):
    """`data` split where its last whole character ends, for a reader
    that has more to read: the rest waits for the bytes that finish it."""
    name = encoding.lower().replace('_', '-')
    if name.startswith('utf-32'):
        cut = len(data) - len(data) % 4
    elif name.startswith('utf-16'):
        cut = len(data) - len(data) % 2
        if cut >= 2:
            last = data[cut - 2:cut]
            big = name.endswith('be') or (
                name in ('utf-16', 'utf16') and data.startswith(BOM_UTF16_BE))
            unit = (last[0] << 8 | last[1]) if big else (last[1] << 8 | last[0])
            # A high surrogate waits for the low one after it.
            if 0xd800 <= unit <= 0xdbff:
                cut -= 2
    elif name in ('utf-8', 'utf8', 'u8', 'utf-8-sig', 'utf8-sig'):
        cut = len(data) - _utf8_unfinished(data)
    else:
        cut = len(data)
    return data[:cut], data[cut:]


def _utf8_unfinished(data):
    """How many bytes at the end of `data` begin a UTF-8 character that
    more bytes could still finish: 0 to 3. Bytes no continuation could
    make valid (a lead byte that begins nothing, an overlong or
    out-of-range start) do not wait: they are an error already."""
    size = len(data)
    for back in (1, 2, 3):
        if back > size:
            break
        lead = data[size - back]
        if lead & 0xc0 == 0x80:
            continue
        if lead < 0xc2 or lead > 0xf4:
            return 0
        need = 2 if lead < 0xe0 else 3 if lead < 0xf0 else 4
        if back >= need:
            return 0
        if back >= 2:
            # The second byte's range is narrower after some leads. A cut
            # surrogate (0xed, then 0xa0 to 0xbf) waits, as CPython's does.
            low, high = 0x80, 0xbf
            if lead == 0xe0:
                low = 0xa0
            elif lead == 0xf0:
                low = 0x90
            elif lead == 0xf4:
                high = 0x8f
            if not low <= data[size - back + 1] <= high:
                return 0
        return back
    return 0


def _buffer(data):
    """The bytes of `data`, an object that holds bytes; anything else is
    refused as CPython's decode functions refuse it."""
    if isinstance(data, bytes):
        return data
    if isinstance(data, bytearray):
        return bytes(data)
    # A memoryview cannot be subclassed; an array can.
    view = getattr(_builtins, 'memoryview', None)
    if view is not None and isinstance(data, view):
        return bytes(data)
    from array import array
    if isinstance(data, array):
        return bytes(data)
    raise TypeError("a bytes-like object is required, not '%s'" % type(data).__name__)


def _after_mark(encoding, first):
    """The encoding a reader goes on in once it has read `first`: the byte
    order its mark gave, and no mark to look for again."""
    name = encoding.lower().replace('_', '-')
    if name in ('utf-16', 'utf16'):
        return 'utf-16-be' if first.startswith(BOM_UTF16_BE) else 'utf-16-le'
    if name in ('utf-32', 'utf32'):
        return 'utf-32-be' if first.startswith(BOM_UTF32_BE) else 'utf-32-le'
    if name in ('utf-8-sig', 'utf8-sig'):
        return 'utf-8'
    return encoding


def _decoder(encoding):
    """CPython's `<encoding>_decode(data, errors='strict', final=False)`:
    the text of `data` and how many of its bytes that took. While more is
    to come (`final` false) a character cut off at the end waits and is
    not counted; at the end it is an error."""
    def decode(data, errors='strict', final=False):
        data = _buffer(data)
        if not final:
            data, _ = _whole_characters(encoding, data)
        return data.decode(encoding, errors), len(data)
    return decode


def _encoder(encoding):
    """CPython's `<encoding>_encode(text, errors='strict')`: the bytes of
    `text` and how many characters they were made of."""
    def encode(text, errors='strict'):
        if not isinstance(text, str):
            raise TypeError("%s_encode() argument 1 must be str, not %s"
                            % (encoding.replace('-', '_'), type(text).__name__))
        return text.encode(encoding, errors), len(text)
    return encode


utf_8_decode = _decoder('utf-8')
utf_16_le_decode = _decoder('utf-16-le')
utf_16_be_decode = _decoder('utf-16-be')
utf_32_le_decode = _decoder('utf-32-le')
utf_32_be_decode = _decoder('utf-32-be')
ascii_decode = _decoder('ascii')
latin_1_decode = _decoder('latin-1')
utf_8_encode = _encoder('utf-8')
utf_16_le_encode = _encoder('utf-16-le')
utf_16_be_encode = _encoder('utf-16-be')
utf_32_le_encode = _encoder('utf-32-le')
utf_32_be_encode = _encoder('utf-32-be')
ascii_encode = _encoder('ascii')
latin_1_encode = _encoder('latin-1')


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


def _refused(exc):
    return TypeError("don't know how to handle %s in error callback" % type(exc).__name__)


def _bounds(exc):
    # What a handler takes of the object: its start and end moved into the
    # object, as CPython moves them (the attributes keep what was given).
    # The object's own length, whatever a subclass says its length is.
    size = (str if isinstance(exc.object, str) else bytes).__len__(exc.object)
    start, end = exc.start, exc.end
    if start < 0:
        start = 0
    if start >= size:
        start = size - 1 if size else 0
    if end < 1:
        end = 1
    if end > size:
        end = size
    return start, end


def _part(exc, start, end):
    # The object's own characters or bytes, whatever a subclass says its
    # items are.
    kind = str if isinstance(exc.object, str) else bytes
    return kind.__getitem__(exc.object, slice(start, end))


def strict_errors(exc):
    if isinstance(exc, BaseException):
        raise exc
    raise TypeError('codec must pass exception instance')


def ignore_errors(exc):
    if isinstance(exc, (UnicodeEncodeError, UnicodeDecodeError, UnicodeTranslateError)):
        return ('', _bounds(exc)[1])
    raise _refused(exc)


def replace_errors(exc):
    if isinstance(exc, (UnicodeEncodeError, UnicodeTranslateError)):
        start, end = _bounds(exc)
        mark = '?' if isinstance(exc, UnicodeEncodeError) else '\ufffd'
        return (mark * max(end - start, 0), end)
    if isinstance(exc, UnicodeDecodeError):
        return ('\ufffd', _bounds(exc)[1])
    raise _refused(exc)


def xmlcharrefreplace_errors(exc):
    if isinstance(exc, UnicodeEncodeError):
        start, end = _bounds(exc)
        return (''.join('&#%d;' % ord(c) for c in _part(exc, start, end)), end)
    raise _refused(exc)


def _escaped(c):
    n = ord(c)
    if n <= 0xff:
        return '\\x%02x' % n
    if n <= 0xffff:
        return '\\u%04x' % n
    return '\\U%08x' % n


def backslashreplace_errors(exc):
    if isinstance(exc, UnicodeDecodeError):
        start, end = _bounds(exc)
        return (''.join('\\x%02x' % b for b in _part(exc, start, end)), end)
    if isinstance(exc, (UnicodeEncodeError, UnicodeTranslateError)):
        start, end = _bounds(exc)
        return (''.join(_escaped(c) for c in _part(exc, start, end)), end)
    raise _refused(exc)


def namereplace_errors(exc):
    if isinstance(exc, UnicodeEncodeError):
        import unicodedata
        out = []
        start, end = _bounds(exc)
        for c in _part(exc, start, end):
            name = unicodedata.name(c, None)
            out.append('\\N{%s}' % name if name is not None else _escaped(c))
        return (''.join(out), end)
    raise _refused(exc)


# The handlers by name: those every codec knows, and those registered.
_error_handlers = {
    'strict': strict_errors,
    'ignore': ignore_errors,
    'replace': replace_errors,
    'xmlcharrefreplace': xmlcharrefreplace_errors,
    'backslashreplace': backslashreplace_errors,
    'namereplace': namereplace_errors,
}


def register_error(name, handler):
    if not isinstance(name, str):
        raise TypeError('register_error() argument 1 must be str, not %s' % type(name).__name__)
    if not callable(handler):
        raise TypeError('handler must be callable')
    _error_handlers[name] = handler


def lookup_error(name):
    if not isinstance(name, str):
        raise TypeError('lookup_error() argument must be str, not %s' % type(name).__name__)
    try:
        return _error_handlers[name]
    except KeyError:
        raise LookupError("unknown error handler name '%s'" % name) from None
