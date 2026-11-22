"""array: sequences of numbers of one C type, stored and written as that
type's bytes in the machine's order, as CPython's are.

The type codes b, B, h, H, i, I, l, L, q, Q, f and d are here; the
character codes u and w are not, and asking for one is an error rather
than an answer made up."""

import struct
from _zlib import changed as _changed

typecodes = "bBuwhHiIlLqQfd"

# The smallest and largest value of each integer type, from its size.
_SIGNED = "bhilq"
_NAMES = {
    "b": "signed char",
    "B": "unsigned byte integer",
    "h": "signed short integer",
    "H": "unsigned short",
    "i": "signed integer",
    "I": "unsigned int",
}
_LONG = (-(1 << 63), (1 << 63) - 1)


def _limits(typecode):
    bits = struct.calcsize("@" + typecode) * 8
    if typecode in _SIGNED:
        return -(1 << (bits - 1)), (1 << (bits - 1)) - 1
    return 0, (1 << bits) - 1


def _check(typecode, value):
    """`value` as an item of `typecode`, or the error CPython gives."""
    if typecode in "fd":
        # A bool is an int, and so a real number, as in CPython.
        if not isinstance(value, (int, float)):
            raise TypeError("must be real number, not %s" % type(value).__name__)
        value = float(value)
        if typecode == "f":
            value = struct.unpack("@f", struct.pack("@f", value))[0]
        return value
    if not isinstance(value, int):
        raise TypeError(
            "'%s' object cannot be interpreted as an integer" % type(value).__name__
        )
    value = int(value)
    low, high = _limits(typecode)
    if low <= value <= high:
        return value
    if typecode in "qQ":
        if value < 0 and typecode == "Q":
            raise OverflowError("can't convert negative int to unsigned")
        raise OverflowError("int too big to convert")
    if typecode in "IL":
        if value < 0:
            raise OverflowError("can't convert negative value to unsigned int")
        if typecode == "L" or value > (1 << 64) - 1:
            raise OverflowError("Python int too large to convert to C unsigned long")
    elif typecode == "l" or not _LONG[0] <= value <= _LONG[1]:
        raise OverflowError("Python int too large to convert to C long")
    side = "less than minimum" if value < low else "greater than maximum"
    raise OverflowError("%s is %s" % (_NAMES[typecode], side))


class array:
    # Each place its items are set or changed says so (`_changed`): what
    # goes through its bytes a piece at a time (`re.finditer`) reads them
    # again only then. What that keeps is no attribute of the array.

    def __init__(self, typecode, initializer=None, /):
        if typecode in ("u", "w"):
            raise NotImplementedError(
                "array type code %r is not implemented here" % typecode
            )
        if not isinstance(typecode, str) or len(typecode) != 1 or typecode not in typecodes:
            raise ValueError(
                "bad typecode (must be b, B, u, w, h, H, i, I, l, L, q, Q, f or d)"
            )
        self.typecode = typecode
        self.itemsize = struct.calcsize("@" + typecode)
        self._items = []
        _changed(self)
        if initializer is None:
            return
        if isinstance(initializer, str):
            raise TypeError(
                "cannot use a str to initialize an array with typecode %r" % typecode
            )
        if isinstance(initializer, (bytes, bytearray)):
            self.frombytes(initializer)
        else:
            self.extend(initializer)

    def append(self, value):
        self._items.append(_check(self.typecode, value))
        _changed(self)

    def extend(self, iterable):
        if isinstance(iterable, array):
            if iterable.typecode != self.typecode:
                raise TypeError("can only extend with array of same kind")
            self._items.extend(iterable._items)
            _changed(self)
            return
        for value in iterable:
            self.append(value)

    def fromlist(self, values):
        if not isinstance(values, list):
            raise TypeError("arg must be list")
        checked = [_check(self.typecode, v) for v in values]
        self._items.extend(checked)
        _changed(self)

    def tolist(self):
        return list(self._items)

    def tobytes(self):
        return b"".join(struct.pack("@" + self.typecode, v) for v in self._items)

    # An array is its items' bytes wherever bytes are wanted, not one
    # byte for each item.
    __bytes__ = tobytes

    def frombytes(self, data):
        data = bytes(data)
        if len(data) % self.itemsize:
            raise ValueError("bytes length not a multiple of item size")
        for (value,) in struct.iter_unpack("@" + self.typecode, data):
            self._items.append(value)
        _changed(self)

    def tofile(self, f):
        f.write(self.tobytes())

    def fromfile(self, f, n):
        if n < 0:
            raise ValueError("negative count")
        data = f.read(self.itemsize * n)
        if not isinstance(data, bytes):
            raise TypeError("read() didn't return bytes")
        # What was read is kept when it is whole items, though too few;
        # a part of an item is an error that leaves the array as it was.
        self.frombytes(data)
        if len(data) != self.itemsize * n:
            raise EOFError("read() didn't return enough bytes")

    def byteswap(self):
        if self.itemsize == 1:
            return
        data = self.tobytes()
        size = self.itemsize
        swapped = b"".join(
            data[i : i + size][::-1] for i in range(0, len(data), size)
        )
        self._items = []
        _changed(self)
        self.frombytes(swapped)

    def count(self, value):
        return self._items.count(value)

    def index(self, value, *bounds):
        try:
            return self._items.index(value, *bounds)
        except ValueError:
            raise ValueError("array.index(x): x not in array") from None

    def insert(self, index, value):
        self._items.insert(index, _check(self.typecode, value))
        _changed(self)

    def pop(self, index=-1):
        if not self._items:
            raise IndexError("pop from empty array")
        value = self._items.pop(index)
        _changed(self)
        return value

    def remove(self, value):
        try:
            self._items.remove(value)
        except ValueError:
            raise ValueError("array.remove(x): x not in array") from None
        _changed(self)

    def reverse(self):
        self._items.reverse()
        _changed(self)

    def __len__(self):
        return len(self._items)

    def __iter__(self):
        return iter(self._items)

    def __contains__(self, value):
        return value in self._items

    def __getitem__(self, index):
        if isinstance(index, slice):
            result = array(self.typecode)
            result._items = self._items[index]
            _changed(result)
            return result
        try:
            return self._items[index]
        except IndexError:
            raise IndexError("array index out of range") from None

    def __setitem__(self, index, value):
        if isinstance(index, slice):
            if not isinstance(value, array) or value.typecode != self.typecode:
                raise TypeError(
                    "can only assign array (not \"%s\") to array slice"
                    % type(value).__name__
                )
            self._items[index] = value._items
            _changed(self)
            return
        try:
            self._items[index] = _check(self.typecode, value)
        except IndexError:
            raise IndexError("array assignment index out of range") from None
        _changed(self)

    def __eq__(self, other):
        if not isinstance(other, array):
            return NotImplemented
        return self._items == other._items

    __hash__ = None

    def __add__(self, other):
        if not isinstance(other, array) or other.typecode != self.typecode:
            raise TypeError("can only append array (not \"%s\") to array" % type(other).__name__)
        result = array(self.typecode)
        result._items = self._items + other._items
        _changed(result)
        return result

    def __radd__(self, other):
        # bytes + array: the bytes, then the array's own.
        if isinstance(other, (bytes, bytearray)):
            return other + self.tobytes()
        return NotImplemented

    def __repr__(self):
        if not self._items:
            return "array(%r)" % self.typecode
        return "array(%r, %r)" % (self.typecode, self._items)


ArrayType = array
