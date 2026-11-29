"""Python's io: the stream classes, the in-memory streams StringIO and
BytesIO, and the buffered and text wrappers over another stream."""

import os
import sys
from _operator import index as _index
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
        # The lines iterating the stream gives, until one goes past
        # `hint`. The stream asks whether it is closed when it is
        # iterated, after `hint` is read.
        hint = _hint(hint)
        lines = []
        length = 0
        for line in self:
            lines.append(line)
            if hint > 0:
                if len(line) > hint - length:
                    break
                length += len(line)
        return lines

    def writelines(self, lines):
        # Asked before any line is looked at: a closed stream refuses even
        # no lines.
        self._checkClosed()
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
        # What `close` gives, as CPython's: a true one keeps the error
        # from going on.
        return self.close()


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
        with _writable(b, "readinto") as view:
            return _read_into(view, self.read)

    def readinto1(self, b):
        with _writable(b, "readinto1") as view:
            return _read_into(view, self.read1)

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
        _refuse_shut(self, "read")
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
        _refuse_shut(self, "read")
        if not self._held:
            self._held = self._more(self.buffer_size if size is None or size < 0 else size)
        if size is None or size < 0:
            size = len(self._held)
        data, self._held = self._held[:size], self._held[size:]
        return data

    # Its own, as CPython's: they read what it holds, not through `read`.
    def readinto(self, b):
        with _writable(b, "readinto") as view:
            _refuse_shut(self, "readinto")
            return _read_into(view, lambda size: BufferedReader.read(self, size))

    def readinto1(self, b):
        with _writable(b, "readinto1") as view:
            _refuse_shut(self, "readinto")
            return _read_into(view, lambda size: BufferedReader.read1(self, size))

    def peek(self, size=0):
        _refuse_shut(self, "peek")
        if not self._held:
            self._held = self._more(self.buffer_size)
        return self._held

    def readline(self, size=-1):
        _refuse_shut(self, "readline")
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
        _refuse_shut(self, "seek")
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
    readinto = BufferedReader.readinto
    readinto1 = BufferedReader.readinto1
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


def _shut(stream):
    # Whether a stream is closed, as `isatty` asks it: a StringIO's comes
    # from IOBase, which asks the stream's `closed`, and a class deriving
    # from it may say anew what that is. A BytesIO has its own, which
    # asks what the stream keeps.
    if isinstance(stream, StringIO):
        return stream.closed
    return stream._Memory__closed


def _not_writable(stream):
    # `closed` is the stream's to say: a program may not set or delete it.
    raise AttributeError(
        "attribute 'closed' of '_io.%s' objects is not writable"
        % ("StringIO" if isinstance(stream, StringIO) else "BytesIO")
    )


def _whole(stream):
    # What an in-memory stream holds, as one value: `_Memory__value`, and
    # then the pieces of `_Memory__tail` written at its end since it was
    # last made one.
    if stream._Memory__tail:
        stream._Memory__tail.insert(0, stream._Memory__value)
        stream._Memory__value = stream._Memory__empty.join(stream._Memory__tail)
        stream._Memory__tail = []
    return stream._Memory__value


def _put(stream, data, pad):
    # Writes `data`, of the kind an in-memory stream holds, where the
    # stream is, over what is there; `pad` fills the way to a place past
    # the end. What is written at the end is kept as a piece, so it costs
    # the piece and not all that is before it. What the streams do to
    # write is here and in the functions by it, not in methods: a class
    # deriving from one of them has the names of its methods for its own.
    at = stream._Memory__at
    size = stream._Memory__size
    if at == size:
        if data:
            stream._Memory__tail.append(data)
    else:
        value = _whole(stream)
        if at > size:
            value = value + pad * (at - size)
        stream._Memory__value = value[:at] + data + value[at + len(data):]
    stream._Memory__at = at + len(data)
    if stream._Memory__at > size:
        stream._Memory__size = stream._Memory__at


def _read(stream, size):
    # Reads up to `size` from where an in-memory stream is: all that is
    # left when `size` is None or negative.
    if size is None or size < 0:
        end = stream._Memory__size
    else:
        end = min(stream._Memory__size, stream._Memory__at + size)
    data = _whole(stream)[stream._Memory__at:end]
    stream._Memory__at = max(stream._Memory__at, end)
    return data


def _readline(stream, size):
    # Reads a line from where an in-memory stream is, of at most `size`
    # when it is a number that is not negative. A StringIO made with
    # `newline` "" ends a line at "\r", "\n" or "\r\n"; any other ends
    # it at the one line end it keeps.
    value = _whole(stream)
    at = stream._Memory__at
    if stream._Memory__any_end:
        feed = value.find("\n", at)
        back = value.find("\r", at)
        if back >= 0 and (feed < 0 or back < feed):
            end = back + 2 if back + 1 == feed else back + 1
        elif feed >= 0:
            end = feed + 1
        else:
            end = len(value)
    else:
        end = value.find(stream._Memory__newline, at)
        end = len(value) if end < 0 else end + len(stream._Memory__newline)
    if size is not None and size >= 0:
        end = min(end, at + size)
    data = value[at:end]
    stream._Memory__at = max(at, end)
    return data


def _write_bytes(stream, data):
    # Writes to a BytesIO bytes, or what a buffer of them holds now (a
    # bytearray, a view, an array of numbers), counted by its bytes.
    data = _buffer_bytes(data)
    if stream._Memory__closed:
        _refuse_closed(stream)
    _put(stream, data, b"\0")
    return len(data)


def _hint(hint):
    # How much IOBase's `readlines` is asked for, read as CPython reads
    # it: None, or what gives a whole number by `__index__`, within what
    # a machine word holds.
    if hint is None:
        return -1
    if not isinstance(hint, int) and not hasattr(type(hint), "__index__"):
        raise TypeError(
            "argument should be integer or None, not '%s'" % type(hint).__name__
        )
    value = _index(hint)
    if not -sys.maxsize - 1 <= value <= sys.maxsize:
        raise OverflowError(
            "cannot fit '%s' into an index-sized integer" % type(hint).__name__
        )
    return value


def _writable(buffer, name):
    # A view of the buffer `name` (`readinto` or `readinto1`) is to read
    # into, refused in CPython's words when it is not one that can be
    # written to in one piece. It is asked before whether the stream is
    # closed, and let go of when the reading is done.
    try:
        view = memoryview(buffer)
    except TypeError:
        view = None
    if view is None or view.readonly or not view.c_contiguous:
        if view is not None:
            view.release()
        raise TypeError(
            "%s() argument must be read-write bytes-like object, not %s"
            % (name, type(buffer).__name__)
        )
    return view


def _read_into(view, read):
    # Reads into `view` what `read` gives for as many bytes as it holds,
    # counted in bytes whatever its items are, as CPython's `readinto`
    # does; gives how many bytes it was given.
    with view.cast("B") as bytes_view:
        data = read(len(bytes_view))
        bytes_view[:len(data)] = data
    return len(data)


def _refuse_shut(stream, what):
    # Refuses what a closed buffered stream is asked, in CPython's words.
    if stream.closed:
        raise ValueError("%s of closed file" % what)


def _state_place(at, item, word):
    # The place a stream's state gives, read as CPython reads it: a whole
    # number, within what a machine word holds, and not negative.
    if not isinstance(at, int):
        raise TypeError(
            "%s item of state must be an integer, %s %s"
            % (item, word, type(at).__name__)
        )
    if not -sys.maxsize - 1 <= at <= sys.maxsize:
        raise OverflowError("Python int too large to convert to C ssize_t")
    if at < 0:
        raise ValueError("position value cannot be negative")
    return int.__int__(at)


def _state_attributes(attributes, item):
    # The attributes a stream's state gives: a dict, or None.
    if attributes is not None and not isinstance(attributes, dict):
        raise TypeError(
            "%s item of state should be a dict, got a %s"
            % (item, type(attributes).__name__)
        )
    return attributes


def _attributes(stream):
    # The attributes a program gave an in-memory stream, as CPython keeps
    # them in its state (None when there are none): not what the stream
    # keeps of its own.
    given = {
        name: value
        for name, value in stream.__dict__.items()
        if not name.startswith("_Memory__")
    }
    return given or None


class _Memory:
    # What a stream keeps of its own is under names that start with
    # `_Memory__`, as CPython keeps it out of a program's reach: a class
    # deriving from one may name its own attributes as it likes.
    _Memory__empty = ""
    # Open until it is closed, even when made without `__init__`, as a
    # copy is before its state is given it. The stream's own methods ask
    # this, as CPython's do, not `closed`: a class deriving from one may
    # say anew what `closed` is, and keep it in attributes the copy has
    # not been given yet.
    _Memory__closed = False
    # Only a StringIO made with `newline` "" ends a line at any end.
    _Memory__any_end = False

    def __init__(self, initial=None):
        # What it holds is `_Memory__value` and then the pieces of
        # `_Memory__tail`, which were written at its end since
        # `_Memory__value` was last made whole (`_whole`). `_Memory__size`
        # is how long the two are together.
        self._Memory__value = self._Memory__empty if initial is None else initial
        self._Memory__tail = []
        self._Memory__size = len(self._Memory__value)
        self._Memory__at = 0
        self._Memory__closed = False

    @property
    def closed(self):
        return self._Memory__closed

    @closed.setter
    def closed(self, value):
        _not_writable(self)

    @closed.deleter
    def closed(self):
        _not_writable(self)

    def getvalue(self):
        if self._Memory__closed:
            _refuse_closed(self)
        return _whole(self)

    def read(self, size=-1):
        if self._Memory__closed:
            _refuse_closed(self)
        return _read(self, size)

    def readline(self, size=-1):
        if self._Memory__closed:
            _refuse_closed(self)
        return _readline(self, size)

    def __iter__(self):
        # A closed BytesIO is still its own iterator; a StringIO refuses.
        if isinstance(self, StringIO) and self.closed:
            _refuse_closed(self, False)
        return self

    def seek(self, offset, whence=0):
        if self._Memory__closed:
            _refuse_closed(self)
        if whence == 1:
            offset += self._Memory__at
        elif whence == 2:
            offset += self._Memory__size
        self._Memory__at = max(0, offset)
        return self._Memory__at

    def tell(self):
        if self._Memory__closed:
            _refuse_closed(self)
        return self._Memory__at

    def truncate(self, size=None):
        if self._Memory__closed:
            _refuse_closed(self)
        if size is None:
            size = self._Memory__at
        self._Memory__value = _whole(self)[:size]
        self._Memory__size = len(self._Memory__value)
        return size

    def flush(self):
        # A closed StringIO lets this be; a BytesIO refuses.
        if self._Memory__closed and not isinstance(self, StringIO):
            _refuse_closed(self)

    def close(self):
        self._Memory__closed = True

    def readable(self):
        if self._Memory__closed:
            _refuse_closed(self)
        return True

    def writable(self):
        if self._Memory__closed:
            _refuse_closed(self)
        return True

    def seekable(self):
        if self._Memory__closed:
            _refuse_closed(self)
        return True

    def isatty(self):
        if _shut(self):
            _refuse_closed(self, False)
        return False

    def __enter__(self):
        # IOBase's for both kinds: it asks `closed`.
        if self.closed:
            _refuse_closed(self, False)
        return self

    def __exit__(self, *exc):
        # What `close` gives, as CPython's: a true one keeps the error
        # from going on.
        return self.close()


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
    if stream._Memory__translates:
        data = _kept_text(stream, data)
    _put(stream, data, "\0")
    return written


def _kept_text(stream, data):
    # The plain text `data` as a StringIO keeps it, the line ends met in
    # it noted where they are told apart.
    if not (stream._Memory__universal or stream._Memory__any_end):
        return data.replace("\n", stream._Memory__newline)
    # Each piece written is whole: a "\r" at its end is a line end
    # by itself, whatever the next piece starts with.
    if "\r" in data or "\n" in data:
        pairs = data.count("\r\n")
        seen = stream._Memory__seen
        if data.count("\r") > pairs:
            seen |= 1
        if data.count("\n") > pairs:
            seen |= 2
        if pairs:
            seen |= 4
        stream._Memory__seen = seen
        if stream._Memory__universal:
            return data.replace("\r\n", "\n").replace("\r", "\n")
    return data


class StringIO(_Memory, TextIOBase):
    _Memory__empty = ""
    _Memory__newline = "\n"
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
        self._Memory__universal = newline is None
        self._Memory__any_end = newline == ""
        self._Memory__newline = newline or "\n"
        self._Memory__translates = newline != "\n"
        self._Memory__seen = 0
        _Memory.__init__(self, "")
        if initial_value:
            # Written as the stream itself writes: a class deriving from
            # this one is not asked (its `write` may count, or refuse).
            _write_text(self, initial_value)
            self._Memory__at = 0

    def write(self, data):
        # What is no text is refused before a closed stream is.
        data = _text(data)
        if self._Memory__closed:
            _refuse_closed(self)
        return _write_text(self, data)

    @property
    def newlines(self):
        # The line ends met in what was written, where they are told
        # apart at all (`newline` None or ""): one, or those met in the
        # order "\r", "\n", "\r\n".
        if self._Memory__closed:
            _refuse_closed(self)
        return _LINE_ENDS[self._Memory__seen]

    def __getstate__(self):
        # What a copy or a pickle keeps, as CPython's: the text, the
        # `newline` it was made with, the place, and the attributes a
        # program gave it.
        if self._Memory__closed:
            _refuse_closed(self)
        if self._Memory__universal:
            newline = None
        elif self._Memory__any_end:
            newline = ""
        else:
            newline = self._Memory__newline
        return (_whole(self), newline, self._Memory__at, _attributes(self))

    def __setstate__(self, state):
        if self._Memory__closed:
            _refuse_closed(self)
        if not isinstance(state, tuple) or len(state) < 4:
            raise TypeError(
                "_io.StringIO.__setstate__ argument should be 4-tuple, got %s"
                % type(state).__name__
            )
        value, newline, at, attributes = state[:4]
        # Made again from the text, as CPython's is, so that the line ends
        # it has are those met; then the text is kept as it was given,
        # for it was kept as `newline` says when it was written.
        StringIO.__init__(self, value, newline)
        if value is not None:
            value = _text(value)
            self._Memory__value = value
            self._Memory__tail = []
            self._Memory__size = len(value)
        self._Memory__at = _state_place(at, "third", "got")
        attributes = _state_attributes(attributes, "fourth")
        if attributes is not None:
            self.__dict__.update(attributes)

    # Its `writelines` and `readlines` are IOBase's, as CPython's are:
    # they write and read its lines through its methods, so a class
    # deriving from it is asked.

    def __next__(self):
        if self._Memory__closed:
            _refuse_closed(self)
        if type(self) is StringIO:
            line = _readline(self, -1)
        else:
            # A class deriving from StringIO is asked for its lines.
            line = self.readline()
            if not isinstance(line, str):
                raise OSError(
                    "readline() should have returned a str object, not '%s'"
                    % type(line).__name__
                )
        if not line:
            raise StopIteration
        return line


class BytesIO(_Memory, BufferedIOBase):
    _Memory__empty = b""
    _Memory__newline = b"\n"

    def __init__(self, initial_bytes=b""):
        if initial_bytes is None:
            initial_bytes = b""
        _Memory.__init__(self, _buffer_bytes(initial_bytes))

    # A BytesIO's methods are its own, as CPython's: they write and read
    # what it keeps, and ask nothing of a class deriving from it.
    def write(self, data):
        return _write_bytes(self, data)

    def writelines(self, lines):
        if self._Memory__closed:
            _refuse_closed(self)
        for line in lines:
            _write_bytes(self, line)

    def read1(self, size=-1):
        if self._Memory__closed:
            _refuse_closed(self)
        return _read(self, size)

    def readinto(self, buffer):
        with _writable(buffer, "readinto") as view:
            if self._Memory__closed:
                _refuse_closed(self)
            return _read_into(view, lambda size: _read(self, size))

    def readlines(self, size=None):
        # The lines until they come to `size` or more. Whether it is
        # closed is asked first, and `size` is a whole number or None.
        if self._Memory__closed:
            _refuse_closed(self)
        if size is None:
            size = -1
        elif not isinstance(size, int):
            raise TypeError(
                "integer argument expected, got '%s'" % type(size).__name__
            )
        elif not -sys.maxsize - 1 <= size <= sys.maxsize:
            raise OverflowError("Python int too large to convert to C ssize_t")
        lines = []
        length = 0
        while True:
            line = _readline(self, -1)
            if not line:
                return lines
            lines.append(line)
            length += len(line)
            if 0 < size <= length:
                return lines

    def __next__(self):
        if self._Memory__closed:
            _refuse_closed(self)
        line = _readline(self, -1)
        if not line:
            raise StopIteration
        return line

    def getbuffer(self):
        if self._Memory__closed:
            _refuse_closed(self)
        return _whole(self)

    def __getstate__(self):
        # What a copy or a pickle keeps, as CPython's: the bytes, the
        # place, and the attributes a program gave it.
        if self._Memory__closed:
            _refuse_closed(self)
        return (_whole(self), self._Memory__at, _attributes(self))

    def __setstate__(self, state):
        if self._Memory__closed:
            _refuse_closed(self)
        if not isinstance(state, tuple) or len(state) < 3:
            raise TypeError(
                "_io.BytesIO.__setstate__ argument should be 3-tuple, got %s"
                % type(state).__name__
            )
        value, at, attributes = state[:3]
        # The bytes are written first, as CPython writes them: where the
        # given place is refused, the stream is at their end.
        _Memory.__init__(self, _buffer_bytes(value))
        self._Memory__at = self._Memory__size
        self._Memory__at = _state_place(at, "second", "not")
        attributes = _state_attributes(attributes, "third")
        if attributes is not None:
            self.__dict__.update(attributes)


def open(file, mode="r", buffering=-1, encoding=None, errors=None, newline=None, closefd=True):
    import builtins
    return builtins.open(file, mode, encoding=encoding, errors=errors, newline=newline)
