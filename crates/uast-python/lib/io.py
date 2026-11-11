"""Python's io, for the in-memory streams: StringIO and BytesIO."""

import os

SEEK_SET = 0
SEEK_CUR = 1
SEEK_END = 2
DEFAULT_BUFFER_SIZE = 8192


class UnsupportedOperation(OSError):
    pass


class _Memory:
    _empty = ""

    def __init__(self, initial=None):
        self._value = self._empty if initial is None else initial
        self._at = 0
        self.closed = False

    def getvalue(self):
        return self._value

    def write(self, data):
        if self.closed:
            raise ValueError("I/O operation on closed file.")
        value = self._value
        if self._at > len(value):
            value = value + self._pad(self._at - len(value))
        self._value = value[: self._at] + data + value[self._at + len(data):]
        self._at += len(data)
        return len(data)

    def writelines(self, lines):
        for line in lines:
            self.write(line)

    def read(self, size=-1):
        if size is None or size < 0:
            end = len(self._value)
        else:
            end = min(len(self._value), self._at + size)
        data = self._value[self._at:end]
        self._at = max(self._at, end)
        return data

    def readline(self, size=-1):
        end = self._value.find(self._newline, self._at)
        end = len(self._value) if end < 0 else end + 1
        if size is not None and size >= 0:
            end = min(end, self._at + size)
        data = self._value[self._at:end]
        self._at = max(self._at, end)
        return data

    def readlines(self, hint=-1):
        lines = []
        while True:
            line = self.readline()
            if not line:
                return lines
            lines.append(line)

    def __iter__(self):
        return iter(self.readlines())

    def seek(self, offset, whence=0):
        if whence == 1:
            offset += self._at
        elif whence == 2:
            offset += len(self._value)
        self._at = max(0, offset)
        return self._at

    def tell(self):
        return self._at

    def truncate(self, size=None):
        if size is None:
            size = self._at
        self._value = self._value[:size]
        return size

    def flush(self):
        pass

    def close(self):
        self.closed = True

    def readable(self):
        return True

    def writable(self):
        return True

    def seekable(self):
        return True

    def isatty(self):
        return False

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        self.close()
        return False


class StringIO(_Memory):
    _empty = ""
    _newline = "\n"

    def __init__(self, initial_value="", newline="\n"):
        _Memory.__init__(self, initial_value or "")

    def _pad(self, count):
        return "\0" * count


class BytesIO(_Memory):
    _empty = b""
    _newline = b"\n"

    def __init__(self, initial_bytes=b""):
        _Memory.__init__(self, bytes(initial_bytes or b""))

    def _pad(self, count):
        return b"\0" * count

    def getbuffer(self):
        return self._value


def open(file, mode="r", buffering=-1, encoding=None, errors=None, newline=None, closefd=True):
    import builtins
    return builtins.open(file, mode, encoding=encoding)
