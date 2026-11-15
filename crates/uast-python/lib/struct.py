"""struct: values packed into bytes and back by a format string. The
packing itself is `_struct`'s; this adds `Struct`, a format read once."""

from _struct import calcsize, error, iter_unpack, pack, unpack, unpack_from

__all__ = [
    "calcsize", "pack", "pack_into", "unpack", "unpack_from", "iter_unpack",
    "Struct", "error",
]


def pack_into(format, buffer, offset, *values):
    data = pack(format, *values)
    size = len(data)
    room = len(buffer)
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
    buffer[at:at + size] = data


class Struct:
    def __init__(self, format):
        if isinstance(format, bytes):
            format = format.decode("latin-1")
        elif not isinstance(format, str):
            raise TypeError(
                "Struct() argument 1 must be a str or bytes object, not %s"
                % type(format).__name__)
        self.size = calcsize(format)
        self.format = format

    def pack(self, *values):
        return pack(self.format, *values)

    def pack_into(self, buffer, offset, *values):
        pack_into(self.format, buffer, offset, *values)

    def unpack(self, buffer):
        return unpack(self.format, buffer)

    def unpack_from(self, buffer, offset=0):
        return unpack_from(self.format, buffer, offset)

    def iter_unpack(self, buffer):
        return iter_unpack(self.format, buffer)

    def __repr__(self):
        return "Struct(%r)" % (self.format,)
