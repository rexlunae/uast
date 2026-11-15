"""zlib's compression, after Python's zlib, on the native _zlib."""

import _zlib
from _zlib import adler32, crc32, held as _held

MAX_WBITS = 15
DEFLATED = 8
DEF_MEM_LEVEL = 8
DEF_BUF_SIZE = 16384
Z_NO_COMPRESSION = 0
Z_BEST_SPEED = 1
Z_BEST_COMPRESSION = 9
Z_DEFAULT_COMPRESSION = -1
Z_DEFAULT_STRATEGY = 0
Z_NO_FLUSH = 0
Z_SYNC_FLUSH = 2
Z_FULL_FLUSH = 3
Z_FINISH = 4
ZLIB_VERSION = "1.3"
ZLIB_RUNTIME_VERSION = "1.3"


class error(Exception):
    pass


def compress(data, /, level=Z_DEFAULT_COMPRESSION, wbits=MAX_WBITS):
    try:
        return _zlib.compress(data, level, wbits)
    except ValueError as e:
        raise error(str(e)) from None


def decompress(data, /, wbits=MAX_WBITS, bufsize=DEF_BUF_SIZE):
    try:
        return _zlib.decompress(data, wbits)
    except ValueError as e:
        raise error(str(e)) from None


class _Compress:
    """Gathers what it is given and deflates it all when flushed."""

    def __init__(self, level, wbits):
        self._level = level
        self._wbits = wbits
        self._pending = []

    def compress(self, data):
        self._pending.append(_held(data))
        return b""

    def flush(self, mode=Z_FINISH):
        # Everything is deflated at the end, as one stream: a flush before
        # it gives nothing yet, and the stream is whole once finished.
        if mode != Z_FINISH:
            return b""
        out = compress(b"".join(self._pending), self._level, self._wbits)
        self._pending = []
        return out


class _Decompress:
    """Gathers what it is given and gives what inflates once all of a
    stream is there."""

    def __init__(self, wbits):
        self._wbits = wbits
        self._pending = b""
        self.unused_data = b""
        self.unconsumed_tail = b""
        self.eof = False

    def decompress(self, data, max_length=0):
        data = _held(data)
        if self.eof:
            self.unused_data += data
            return b""
        self._pending += data
        try:
            out, used = _zlib.decompress_stream(self._pending, self._wbits)
        except ValueError as e:
            if "-5" in str(e):
                return b""
            raise error(str(e)) from None
        self.unused_data = self._pending[used:]
        self._pending = b""
        self.eof = True
        return out

    def flush(self, length=DEF_BUF_SIZE):
        return b""


def compressobj(level=Z_DEFAULT_COMPRESSION, method=DEFLATED, wbits=MAX_WBITS,
                memLevel=DEF_MEM_LEVEL, strategy=Z_DEFAULT_STRATEGY, zdict=None):
    return _Compress(level, wbits)


def decompressobj(wbits=MAX_WBITS, zdict=None):
    return _Decompress(wbits)


class _ZlibDecompressor:
    """One stream inflated as it arrives, giving at most `max_length`
    bytes each time and keeping the rest for the next call."""

    def __init__(self, wbits=MAX_WBITS, zdict=b""):
        self._stream = _Decompress(wbits)
        self._ready = b""
        self.needs_input = True

    @property
    def eof(self):
        return self._stream.eof and not self._ready

    @property
    def unused_data(self):
        return self._stream.unused_data

    def decompress(self, data, max_length=-1):
        self._ready += self._stream.decompress(data)
        if max_length is None or max_length < 0:
            out, self._ready = self._ready, b""
        else:
            out, self._ready = self._ready[:max_length], self._ready[max_length:]
        self.needs_input = not self._stream.eof and not self._ready
        return out
