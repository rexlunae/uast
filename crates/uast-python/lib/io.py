"""Python's io: the stream classes, the in-memory streams StringIO and
BytesIO, and the buffered and text wrappers over another stream."""

import os
from _zlib import held as _buffer_bytes

SEEK_SET = 0
SEEK_CUR = 1
SEEK_END = 2
DEFAULT_BUFFER_SIZE = 8192


class UnsupportedOperation(OSError, ValueError):
    pass


def text_encoding(encoding, stacklevel=2):
    """The encoding text is read and written in when none is given."""
    return "utf-8" if encoding is None else encoding


class IOBase:
    """What every stream has: closing, lines and the context manager."""

    closed = False

    def close(self):
        if not self.closed:
            try:
                self.flush()
            finally:
                self.closed = True

    def flush(self):
        if self.closed:
            raise ValueError("I/O operation on closed file.")

    def readable(self):
        return False

    def writable(self):
        return False

    def seekable(self):
        return False

    def isatty(self):
        return False

    def fileno(self):
        raise UnsupportedOperation("fileno")

    def seek(self, offset, whence=0):
        raise UnsupportedOperation("seek")

    def tell(self):
        return self.seek(0, 1)

    def truncate(self, size=None):
        raise UnsupportedOperation("truncate")

    def _checkClosed(self, msg=None):
        if self.closed:
            raise ValueError("I/O operation on closed file." if msg is None else msg)

    def _checkReadable(self, msg=None):
        if not self.readable():
            raise UnsupportedOperation("File or stream is not readable." if msg is None else msg)

    def _checkWritable(self, msg=None):
        if not self.writable():
            raise UnsupportedOperation("File or stream is not writable." if msg is None else msg)

    def _checkSeekable(self, msg=None):
        if not self.seekable():
            raise UnsupportedOperation("File or stream is not seekable." if msg is None else msg)

    def readline(self, size=-1):
        out = []
        while size is None or size < 0 or len(out) < size:
            c = self.read(1)
            if not c:
                break
            out.append(c)
            if c in (b"\n", "\n"):
                break
        if out and isinstance(out[0], str):
            return "".join(out)
        return b"".join(out)

    def readlines(self, hint=-1):
        lines = []
        total = 0
        while True:
            line = self.readline()
            if not line:
                return lines
            lines.append(line)
            total += len(line)
            if hint is not None and 0 < hint <= total:
                return lines

    def writelines(self, lines):
        for line in lines:
            self.write(line)

    def __iter__(self):
        self._checkClosed()
        return self

    def __next__(self):
        line = self.readline()
        if not line:
            raise StopIteration
        return line

    def __enter__(self):
        self._checkClosed()
        return self

    def __exit__(self, *exc):
        self.close()
        return False


class RawIOBase(IOBase):
    """A stream of bytes without a buffer, read through `readinto`."""

    def read(self, size=-1):
        if size is None or size < 0:
            return self.readall()
        b = bytearray(size)
        n = self.readinto(b)
        if n is None:
            return None
        return bytes(b[:n])

    def readall(self):
        out = []
        while True:
            data = self.read(DEFAULT_BUFFER_SIZE)
            if not data:
                break
            out.append(data)
        return b"".join(out)

    def readinto(self, b):
        raise UnsupportedOperation("readinto")

    def write(self, b):
        raise UnsupportedOperation("write")


class BufferedIOBase(IOBase):
    """A stream of bytes read and written in whole pieces."""

    def read(self, size=-1):
        raise UnsupportedOperation("read")

    def read1(self, size=-1):
        return self.read(size)

    def readinto(self, b):
        data = self.read(len(b))
        n = len(data)
        b[:n] = data
        return n

    readinto1 = readinto

    def write(self, b):
        raise UnsupportedOperation("write")

    def detach(self):
        raise UnsupportedOperation("detach")


class TextIOBase(IOBase):
    """A stream of text."""

    encoding = None
    errors = None
    newlines = None

    def read(self, size=-1):
        raise UnsupportedOperation("read")

    def write(self, s):
        raise UnsupportedOperation("write")

    def detach(self):
        raise UnsupportedOperation("detach")


class BufferedReader(BufferedIOBase):
    """Reads `raw` in pieces, keeping what was read and not yet given."""

    def __init__(self, raw, buffer_size=DEFAULT_BUFFER_SIZE):
        self.raw = raw
        self.buffer_size = buffer_size
        self._held = b""

    def readable(self):
        return True

    def seekable(self):
        return self.raw.seekable()

    def _more(self, size):
        data = self.raw.read(size)
        return data or b""

    def read(self, size=-1):
        self._checkClosed()
        if size is None or size < 0:
            rest = self.raw.readall() if hasattr(self.raw, "readall") else self.raw.read()
            data = self._held + (rest or b"")
            self._held = b""
            return data
        while len(self._held) < size:
            more = self._more(max(size - len(self._held), self.buffer_size))
            if not more:
                break
            self._held += more
        data, self._held = self._held[:size], self._held[size:]
        return data

    def read1(self, size=-1):
        if not self._held:
            self._held = self._more(self.buffer_size if size is None or size < 0 else size)
        if size is None or size < 0:
            size = len(self._held)
        data, self._held = self._held[:size], self._held[size:]
        return data

    def peek(self, size=0):
        if not self._held:
            self._held = self._more(self.buffer_size)
        return self._held

    def readline(self, size=-1):
        while b"\n" not in self._held:
            more = self._more(self.buffer_size)
            if not more:
                break
            self._held += more
        end = self._held.find(b"\n")
        end = len(self._held) if end < 0 else end + 1
        if size is not None and size >= 0:
            end = min(end, size)
        data, self._held = self._held[:end], self._held[end:]
        return data

    def seek(self, offset, whence=0):
        if whence == 1:
            offset -= len(self._held)
        self._held = b""
        return self.raw.seek(offset, whence)

    def tell(self):
        return self.raw.tell() - len(self._held)

    def close(self):
        if not self.closed:
            self.raw.close()
            self.closed = True

    def detach(self):
        raw, self.raw = self.raw, None
        return raw

    @property
    def name(self):
        return self.raw.name

    @property
    def mode(self):
        return self.raw.mode


class BufferedWriter(BufferedIOBase):
    """Writes to `raw`."""

    def __init__(self, raw, buffer_size=DEFAULT_BUFFER_SIZE):
        self.raw = raw
        self.buffer_size = buffer_size

    def writable(self):
        return True

    def write(self, b):
        self._checkClosed()
        self.raw.write(bytes(b))
        return len(b)

    def flush(self):
        self._checkClosed()
        if hasattr(self.raw, "flush"):
            self.raw.flush()

    def close(self):
        if not self.closed:
            self.flush()
            self.raw.close()
            self.closed = True

    def detach(self):
        raw, self.raw = self.raw, None
        return raw


class BufferedRandom(BufferedIOBase):
    """Reads and writes `raw`, as a binary file opened with `+` does."""

    def __init__(self, raw, buffer_size=DEFAULT_BUFFER_SIZE):
        BufferedReader.__init__(self, raw, buffer_size)

    readable = BufferedReader.readable
    seekable = BufferedReader.seekable
    _more = BufferedReader._more
    read = BufferedReader.read
    read1 = BufferedReader.read1
    peek = BufferedReader.peek
    readline = BufferedReader.readline
    seek = BufferedReader.seek
    tell = BufferedReader.tell
    writable = BufferedWriter.writable
    flush = BufferedWriter.flush
    close = BufferedWriter.close
    detach = BufferedReader.detach
    name = BufferedReader.name
    mode = BufferedReader.mode

    def write(self, b):
        self._checkClosed()
        if self._held:
            self.raw.seek(-len(self._held), 1)
            self._held = b""
        self.raw.write(bytes(b))
        return len(b)

class TextIOWrapper(TextIOBase):
    """Text read from and written to a stream of bytes in an encoding."""

    def __init__(self, buffer, encoding=None, errors=None, newline=None,
                 line_buffering=False, write_through=False):
        self.buffer = buffer
        self.encoding = encoding or "utf-8"
        self.errors = errors or "strict"
        self._newline = newline
        self._cr = False
        self.line_buffering = line_buffering

    def readable(self):
        return self.buffer.readable()

    def writable(self):
        return self.buffer.writable()

    def seekable(self):
        return self.buffer.seekable()

    def _decode(self, data):
        text = data.decode(self.encoding, self.errors)
        if self._newline is None:
            # A "\r\n" cut between reads is one newline: the "\r" was
            # given as one, so the "\n" after it is dropped.
            if self._cr and text.startswith("\n"):
                text = text[1:]
                self._cr = False
            if text:
                self._cr = text.endswith("\r")
            text = text.replace("\r\n", "\n").replace("\r", "\n")
        return text

    def read(self, size=-1):
        self._checkClosed()
        if size is None or size < 0:
            return self._decode(self.buffer.read())
        out = ""
        while len(out) < size:
            data = self.buffer.read(size - len(out))
            if not data:
                break
            # Whole characters only: finish one cut in the middle.
            while True:
                try:
                    out += self._decode(data)
                    break
                except UnicodeDecodeError:
                    more = self.buffer.read(1)
                    if not more:
                        raise
                    data += more
        return out

    def readline(self, size=-1):
        self._checkClosed()
        return self._decode(self.buffer.readline())

    def write(self, s):
        self._checkClosed()
        if self._newline not in (None, "", "\n"):
            s = s.replace("\n", self._newline)
        self.buffer.write(s.encode(self.encoding, self.errors))
        if self.line_buffering and "\n" in s:
            self.flush()
        return len(s)

    def flush(self):
        self._checkClosed()
        self.buffer.flush()

    def close(self):
        if not self.closed:
            try:
                self.flush()
            finally:
                self.buffer.close()
                self.closed = True

    def detach(self):
        buffer, self.buffer = self.buffer, None
        return buffer

    @property
    def name(self):
        return self.buffer.name


def _refuse_closed(stream, own=True):
    # Refuses what a closed in-memory stream is asked, in CPython's
    # words: a StringIO's own methods say it without the full stop; those
    # all streams share (`own` false), and a BytesIO's, say it with one.
    if own and isinstance(stream, StringIO):
        raise ValueError("I/O operation on closed file")
    raise ValueError("I/O operation on closed file.")


def _whole(stream):
    # What an in-memory stream holds, as one value: `_value`, and then
    # the pieces of `_tail` written at its end since it was last made one.
    if stream._tail:
        stream._tail.insert(0, stream._value)
        stream._value = stream._empty.join(stream._tail)
        stream._tail = []
    return stream._value


def _put(stream, data, pad):
    # Writes `data`, of the kind an in-memory stream holds, where the
    # stream is, over what is there; `pad` fills the way to a place past
    # the end. What is written at the end is kept as a piece, so it costs
    # the piece and not all that is before it. What the streams do to
    # write is here and in the functions by it, not in methods: a class
    # deriving from one of them has the names of its methods for its own.
    at = stream._at
    size = stream._size
    if at == size:
        if data:
            stream._tail.append(data)
    else:
        value = _whole(stream)
        if at > size:
            value = value + pad * (at - size)
        stream._value = value[:at] + data + value[at + len(data):]
    stream._at = at + len(data)
    if stream._at > size:
        stream._size = stream._at


class _Memory:
    _empty = ""

    def __init__(self, initial=None):
        # What it holds is `_value` and then the pieces of `_tail`, which
        # were written at its end since `_value` was last made whole
        # (`_whole`). `_size` is how long the two are together.
        self._value = self._empty if initial is None else initial
        self._tail = []
        self._size = len(self._value)
        self._at = 0
        self.closed = False

    def getvalue(self):
        if self.closed:
            _refuse_closed(self)
        return _whole(self)

    def writelines(self, lines):
        # Asked before any line is looked at: a closed stream refuses even
        # no lines, and a line that is not its kind of data.
        if self.closed:
            _refuse_closed(self, False)
        for line in lines:
            self.write(line)

    def read(self, size=-1):
        if self.closed:
            _refuse_closed(self)
        if size is None or size < 0:
            end = self._size
        else:
            end = min(self._size, self._at + size)
        data = _whole(self)[self._at:end]
        self._at = max(self._at, end)
        return data

    def readline(self, size=-1):
        if self.closed:
            _refuse_closed(self)
        value = _whole(self)
        end = value.find(self._newline, self._at)
        end = len(value) if end < 0 else end + len(self._newline)
        if size is not None and size >= 0:
            end = min(end, self._at + size)
        data = value[self._at:end]
        self._at = max(self._at, end)
        return data

    def readlines(self, hint=-1):
        if self.closed:
            _refuse_closed(self, False)
        lines = []
        while True:
            line = self.readline()
            if not line:
                return lines
            lines.append(line)

    def __iter__(self):
        # A closed BytesIO is still its own iterator; a StringIO refuses.
        if self.closed and isinstance(self, StringIO):
            _refuse_closed(self, False)
        return self

    def __next__(self):
        if self.closed:
            _refuse_closed(self)
        line = self.readline()
        if not line:
            raise StopIteration
        return line

    def seek(self, offset, whence=0):
        if self.closed:
            _refuse_closed(self)
        if whence == 1:
            offset += self._at
        elif whence == 2:
            offset += self._size
        self._at = max(0, offset)
        return self._at

    def tell(self):
        if self.closed:
            _refuse_closed(self)
        return self._at

    def truncate(self, size=None):
        if self.closed:
            _refuse_closed(self)
        if size is None:
            size = self._at
        self._value = _whole(self)[:size]
        self._size = len(self._value)
        return size

    def flush(self):
        # A closed StringIO lets this be; a BytesIO refuses.
        if self.closed and not isinstance(self, StringIO):
            _refuse_closed(self)

    def close(self):
        self.closed = True

    def readable(self):
        if self.closed:
            _refuse_closed(self)
        return True

    def writable(self):
        if self.closed:
            _refuse_closed(self)
        return True

    def seekable(self):
        if self.closed:
            _refuse_closed(self)
        return True

    def isatty(self):
        if self.closed:
            _refuse_closed(self, False)
        return False

    def __enter__(self):
        if self.closed:
            _refuse_closed(self, False)
        return self

    def __exit__(self, *exc):
        self.close()
        return False


# What `StringIO.newlines` says for each set of line ends met: "\r" is
# 1, "\n" is 2 and "\r\n" is 4.
_LINE_ENDS = (
    None,
    "\r",
    "\n",
    ("\r", "\n"),
    "\r\n",
    ("\r", "\r\n"),
    ("\n", "\r\n"),
    ("\r", "\n", "\r\n"),
)


def _text(data):
    # The text given to a stream of text. For an object of a class
    # deriving from `str` it is the text the object is, and the class is
    # asked nothing: it may say anew how it is counted, searched or added
    # to, or that it is empty.
    if type(data) is str:
        return data
    if not isinstance(data, str):
        raise TypeError(
            "string argument expected, got '%s'" % type(data).__name__
        )
    return str.__str__(data)


def _write_text(stream, data):
    # Writes the plain text `data` to a StringIO, kept as its `newline`
    # has it. What the caller is told was written is what it gave.
    written = len(data)
    if stream._translates:
        data = _kept_text(stream, data)
    _put(stream, data, "\0")
    return written


def _kept_text(stream, data):
    # The plain text `data` as a StringIO keeps it, the line ends met in
    # it noted where they are told apart.
    if not (stream._universal or stream._any_end):
        return data.replace("\n", stream._newline)
    # Each piece written is whole: a "\r" at its end is a line end
    # by itself, whatever the next piece starts with.
    if "\r" in data or "\n" in data:
        pairs = data.count("\r\n")
        seen = stream._seen
        if data.count("\r") > pairs:
            seen |= 1
        if data.count("\n") > pairs:
            seen |= 2
        if pairs:
            seen |= 4
        stream._seen = seen
        if stream._universal:
            return data.replace("\r\n", "\n").replace("\r", "\n")
    return data


class StringIO(_Memory, TextIOBase):
    _empty = ""
    _newline = "\n"
    line_buffering = False

    def __init__(self, initial_value="", newline="\n"):
        if newline is not None and not isinstance(newline, str):
            raise TypeError(
                "newline must be str or None, not %s" % type(newline).__name__
            )
        if newline is not None:
            newline = _text(newline)
        if newline not in (None, "", "\n", "\r", "\r\n"):
            raise ValueError("illegal newline value: %r" % (newline,))
        if initial_value is not None and not isinstance(initial_value, str):
            raise TypeError(
                "initial_value must be str or None, not %s"
                % type(initial_value).__name__
            )
        # The text given, before it is asked whether there is any: a
        # class deriving from `str` may say its text is empty.
        if initial_value is not None:
            initial_value = _text(initial_value)
        # What is written is kept as `newline` says: with None, "\r\n"
        # and "\r" become "\n"; with "\r" or "\r\n", "\n" becomes that,
        # and a line ends there. With "", nothing is changed and a line
        # ends at any of the three. All of it is said anew each time, so
        # a stream made again keeps nothing of how it was made before.
        self._universal = newline is None
        self._any_end = newline == ""
        self._newline = newline or "\n"
        self._translates = newline != "\n"
        self._seen = 0
        _Memory.__init__(self, "")
        if initial_value:
            # Written as the stream itself writes: a class deriving from
            # this one is not asked (its `write` may count, or refuse).
            _write_text(self, initial_value)
            self._at = 0

    def write(self, data):
        # What is no text is refused before a closed stream is.
        data = _text(data)
        if self.closed:
            _refuse_closed(self)
        return _write_text(self, data)

    @property
    def newlines(self):
        # The line ends met in what was written, where they are told
        # apart at all (`newline` None or ""): one, or those met in the
        # order "\r", "\n", "\r\n".
        if self.closed:
            _refuse_closed(self)
        return _LINE_ENDS[self._seen]

    def readline(self, size=-1):
        if not self._any_end:
            return _Memory.readline(self, size)
        if self.closed:
            _refuse_closed(self)
        value = _whole(self)
        at = self._at
        feed = value.find("\n", at)
        back = value.find("\r", at)
        if back >= 0 and (feed < 0 or back < feed):
            end = back + 2 if back + 1 == feed else back + 1
        elif feed >= 0:
            end = feed + 1
        else:
            end = len(value)
        if size is not None and size >= 0:
            end = min(end, at + size)
        data = value[at:end]
        self._at = max(at, end)
        return data


class BytesIO(_Memory, BufferedIOBase):
    _empty = b""
    _newline = b"\n"

    def __init__(self, initial_bytes=b""):
        if initial_bytes is None:
            initial_bytes = b""
        _Memory.__init__(self, _buffer_bytes(initial_bytes))

    def write(self, data):
        # Bytes, or what a buffer of them holds now (a bytearray, a
        # view, an array of numbers), counted by its bytes.
        data = _buffer_bytes(data)
        if self.closed:
            _refuse_closed(self)
        _put(self, data, b"\0")
        return len(data)

    def getbuffer(self):
        if self.closed:
            _refuse_closed(self)
        return _whole(self)


def open(file, mode="r", buffering=-1, encoding=None, errors=None, newline=None, closefd=True):
    import builtins
    return builtins.open(file, mode, encoding=encoding, errors=errors, newline=newline)
