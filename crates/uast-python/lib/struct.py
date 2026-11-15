"""struct: values packed into bytes and back by a format string. The
packing itself is `_struct`'s; this adds `Struct`, a format read once."""

from _struct import (
    calcsize, error, iter_unpack, pack, read_format, unpack, unpack_from,
)

__all__ = [
    "calcsize", "pack", "pack_into", "unpack", "unpack_from", "iter_unpack",
    "Struct", "error",
]


def pack_into(format, buffer, offset, *values):
    # A buffer's room is its bytes: an array has `itemsize` for each item.
    from array import array
    if isinstance(buffer, bytearray):
        width = 1
    elif isinstance(buffer, array):
        width = buffer.itemsize
    else:
        raise TypeError(
            "argument must be read-write bytes-like object, not %s"
            % type(buffer).__name__)
    data = pack(format, *values)
    size = len(data)
    room = len(buffer) * width
    at = offset
    if at < 0:
        if at + size > 0:
            raise error("no space to pack %d bytes at offset %d" % (size, offset))
        if at + room < 0:
            raise error("offset %d out of range for %d-byte buffer" % (offset, room))
        at += room
    if room - at < size:
        raise error(
            "pack_into requires a buffer of at least %d bytes for packing %d "
            "bytes at offset %d (actual buffer size is %d)"
            % (at + size, size, at, room))
    if isinstance(buffer, bytearray):
        buffer[at:at + size] = data
        return
    # An array's slice takes only an array, of bytes as of anything else:
    # the items the bytes fall in are read as bytes, changed and put back.
    first = at // width
    last = (at + size + width - 1) // width
    held = bytearray(buffer[first:last].tobytes())
    start = at - first * width
    held[start:start + size] = data
    buffer[first:last] = array(buffer.typecode, bytes(held))


class Struct:
    def __init__(self, format):
        if isinstance(format, bytes):
            format = format.decode("latin-1")
        elif not isinstance(format, str):
            raise TypeError(
                "Struct() argument 1 must be a str or bytes object, not %s"
                % type(format).__name__)
        # The format is read here, once; the functions take it as read.
        self._read = read_format(format)
        self.size = calcsize(self._read)
        self.format = format

    def pack(self, *values):
        return pack(self._read, *values)

    def pack_into(self, buffer, offset, *values):
        pack_into(self._read, buffer, offset, *values)

    def unpack(self, buffer):
        return unpack(self._read, buffer)

    def unpack_from(self, buffer, offset=0):
        return unpack_from(self._read, buffer, offset)

    def iter_unpack(self, buffer):
        return iter_unpack(self._read, buffer)

    def __repr__(self):
        return "Struct(%r)" % (self.format,)
