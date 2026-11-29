"""array: sequences of numbers of one C type, stored and written as that
type's bytes in the machine's order, as CPython's are.

The type codes b, B, h, H, i, I, l, L, q, Q, f and d are here; the
character codes u and w are not, and asking for one is an error rather
than an answer made up."""

import operator
import struct
import sys
from _zlib import changed as _changed
from _zlib import exports as _exports
from _zlib import items as _items
from _zlib import code as _code
from _zlib import set_code as _set_code
from _zlib import set_items as _set_items

typecodes = "bBuwhHiIlLqQfd"

# How many bytes an item of each type code takes on this machine.
_SIZES = {code: struct.calcsize("@" + code) for code in "bBhHiIlLqQfd"}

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
    # The number an int is, without asking a class deriving from int what
    # it says it is, as CPython reads it.
    value = int.__int__(value)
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


def _name(value):
    return "None" if value is None else type(value).__name__


def _typecode(typecode):
    # `typecode` as a type code of this module, or the error CPython
    # gives for it.
    if not isinstance(typecode, str) or len(typecode) != 1:
        raise TypeError(
            "array() argument 1 must be a unicode character, not %s" % _name(typecode)
        )
    if typecode in ("u", "w"):
        raise NotImplementedError(
            "array type code %r is not implemented here" % typecode
        )
    if typecode not in typecodes:
        raise ValueError(
            "bad typecode (must be b, B, u, w, h, H, i, I, l, L, q, Q, f or d)"
        )
    return typecode


def _as_index(value, method):
    # What `value.__index__` gives, which has to be a whole number.
    result = method(value)
    if not isinstance(result, int):
        raise TypeError("__index__ returned non-int (type %s)" % type(result).__name__)
    return int(result)


def _index(index):
    # `index` as a place in an array, or the error CPython gives for it.
    if isinstance(index, int):
        return index
    method = getattr(type(index), "__index__", None)
    if method is None:
        raise TypeError("array indices must be integers")
    return _as_index(index, method)


def _times(n):
    # How many times an array is repeated, from what multiplies it.
    if isinstance(n, int):
        return n
    method = getattr(type(n), "__index__", None)
    if method is None:
        raise TypeError("can't multiply sequence by non-int of type '%s'" % type(n).__name__)
    return _as_index(n, method)


def _resizable(a):
    # An array may not change its size while anything holds its bytes (a
    # search going through them): CPython's would move them.
    if _exports(a):
        raise BufferError("cannot resize an array that is exporting buffers")


def _sized(a, size):
    # The array is to hold `size` items, which may be as many as it holds:
    # that it may do while its bytes are held.
    if size != len(_items(a)):
        _resizable(a)


def _not_writable(name):
    def refuse(self, *value):
        raise AttributeError(
            "attribute '%s' of 'array.array' objects is not writable" % name
        )
    return refuse


class array:
    # An array is made by `__new__`, as CPython makes it, so a class
    # deriving from this one need not ask for it in its own `__init__`.
    # Its type code and its items (`_code`, `_items`) are kept with it and
    # are no attributes, so such a class has every name for its own. Its
    # list of items is given once, when it is made, and only changed in
    # place after: a method holding it while the program runs (an
    # iterable's next item, an `__index__`) still holds the array's. Each
    # place that changes the items says so (`_changed`): what goes through
    # its bytes a piece at a time (`re.finditer`) reads them again only
    # then.

    def __new__(cls, *given, **named):
        if named:
            raise TypeError("array.array() takes no keyword arguments")
        if not given:
            raise TypeError("array() takes at least 1 argument (0 given)")
        if len(given) > 2:
            raise TypeError("array() takes at most 2 arguments (%d given)" % len(given))
        if not isinstance(cls, type):
            raise TypeError(
                "array.array.__new__(X): X is not a type object (%s)" % _name(cls)
            )
        if not issubclass(cls, array):
            raise TypeError(
                "array.array.__new__(%s): %s is not a subtype of array.array"
                % (cls.__name__, cls.__name__)
            )
        typecode = _typecode(given[0])
        self = object.__new__(cls)
        _set_code(self, typecode)
        _set_items(self, [])
        if len(given) == 1:
            return self
        initializer = given[1]
        if isinstance(initializer, str):
            raise TypeError(
                "cannot use a str to initialize an array with typecode %r" % typecode
            )
        # Made as this class makes it: a class deriving from it is not
        # asked (its `extend` may count, or refuse).
        if isinstance(initializer, (bytes, bytearray)):
            array.frombytes(self, initializer)
        else:
            array.extend(self, initializer)
        return self

    def __init__(self, *given, **named):
        # What `__new__` was given; an array made is not made again.
        pass

    # Read as CPython's are, and not set.
    typecode = property(_code, _not_writable("typecode"), _not_writable("typecode"))
    itemsize = property(
        lambda self: _SIZES[_code(self)],
        _not_writable("itemsize"),
        _not_writable("itemsize"),
    )

    def append(self, value):
        value = _check(_code(self), value)
        _resizable(self)
        _items(self).append(value)
        _changed(self)

    def extend(self, iterable):
        if isinstance(iterable, array):
            if _code(iterable) != _code(self):
                raise TypeError("can only extend with array of same kind")
            _sized(self, len(_items(self)) + len(_items(iterable)))
            _items(self).extend(_items(iterable))
            _changed(self)
            return
        # One item at a time, as CPython takes them: those before one
        # that is refused stay.
        items = _items(self)
        code = _code(self)
        try:
            for value in iterable:
                value = _check(code, value)
                _resizable(self)
                items.append(value)
        finally:
            _changed(self)

    def fromlist(self, values):
        if not isinstance(values, list):
            raise TypeError("arg must be list")
        # The list's own length and items, as CPython reads them, not
        # what a class deriving from list says they are.
        count = list.__len__(values)
        if not count:
            return
        code = _code(self)
        items = _items(self)
        # Made longer first, as CPython makes it, then each item checked
        # and put in its place, so that what holds the array from then on
        # holds it at its new size.
        _resizable(self)
        before = len(items)
        items.extend([0.0 if code in "fd" else 0] * count)
        try:
            for place in range(count):
                value = _check(code, list.__getitem__(values, place))
                items[len(items) - count + place] = value
                if list.__len__(values) != count:
                    raise RuntimeError("list changed size during iteration")
        except BaseException:
            # Back to the size it had, which what holds it now refuses.
            _resizable(self)
            del items[before:]
            raise
        finally:
            _changed(self)

    def tolist(self):
        return list(_items(self))

    def tobytes(self):
        return b"".join(struct.pack("@" + _code(self), v) for v in _items(self))

    # An array is its items' bytes wherever bytes are wanted, not one
    # byte for each item.
    __bytes__ = tobytes

    def frombytes(self, data):
        data = bytes(data)
        if len(data) % _SIZES[_code(self)]:
            raise ValueError("bytes length not a multiple of item size")
        _sized(self, len(_items(self)) + len(data) // _SIZES[_code(self)])
        for (value,) in struct.iter_unpack("@" + _code(self), data):
            _items(self).append(value)
        _changed(self)

    def tofile(self, f):
        f.write(array.tobytes(self))

    def fromfile(self, f, n):
        if n < 0:
            raise ValueError("negative count")
        data = f.read(_SIZES[_code(self)] * n)
        if not isinstance(data, bytes):
            raise TypeError("read() didn't return bytes")
        # What was read is kept when it is whole items, though too few;
        # a part of an item is an error that leaves the array as it was.
        array.frombytes(self, data)
        if len(data) != _SIZES[_code(self)] * n:
            raise EOFError("read() didn't return enough bytes")

    def byteswap(self):
        if _SIZES[_code(self)] == 1:
            return
        data = array.tobytes(self)
        size = _SIZES[_code(self)]
        swapped = b"".join(
            data[i : i + size][::-1] for i in range(0, len(data), size)
        )
        # In place: what is putting items into this array now (an extend
        # whose iterable swaps it) goes on putting them into this one.
        _items(self)[:] = [v for (v,) in struct.iter_unpack("@" + _code(self), swapped)]
        _changed(self)

    def count(self, value):
        return _items(self).count(value)

    def index(self, value, *bounds):
        try:
            return _items(self).index(value, *bounds)
        except ValueError:
            raise ValueError("array.index(x): x not in array") from None

    def insert(self, index, value):
        value = _check(_code(self), value)
        _resizable(self)
        _items(self).insert(index, value)
        _changed(self)

    def pop(self, index=-1):
        index = operator.index(index)
        if not _items(self):
            raise IndexError("pop from empty array")
        if not -len(_items(self)) <= index < len(_items(self)):
            raise IndexError("pop index out of range")
        _resizable(self)
        value = _items(self).pop(index)
        _changed(self)
        return value

    def remove(self, value):
        # Each item is compared once, in order, while the array still has
        # it, and the first equal one is taken out, without comparing again.
        place = 0
        while place < len(_items(self)):
            item = _items(self)[place]
            if item is value or item == value:
                _resizable(self)
                del _items(self)[place]
                _changed(self)
                return
            place += 1
        raise ValueError("array.remove(x): x not in array")

    def reverse(self):
        _items(self).reverse()
        _changed(self)

    def __len__(self):
        return len(_items(self))

    def __iter__(self):
        return iter(_items(self))

    def __contains__(self, value):
        return value in _items(self)

    def __getitem__(self, index):
        if isinstance(index, slice):
            result = array(_code(self))
            _set_items(result, _items(self)[index])
            return result
        try:
            return _items(self)[_index(index)]
        except IndexError:
            raise IndexError("array index out of range") from None

    def __setitem__(self, index, value):
        if isinstance(index, slice):
            if not isinstance(value, array):
                raise TypeError(
                    "can only assign array (not \"%s\") to array slice"
                    % type(value).__name__
                )
            if _code(value) != _code(self):
                raise TypeError("bad argument type for built-in operation")
            # Taken before any is put: an array may be given itself.
            given = list(_items(value))
            # The bounds are asked for once, as CPython asks: what they
            # say is where the items go.
            items = _items(self)
            start, stop, step = index.indices(len(items))
            # While its bytes are held, an array may have no slice taken
            # out, not even an empty one, nor put in its place one of
            # another size.
            if not given or len(given) != len(range(start, stop, step)):
                _resizable(self)
            if step == 1:
                items[start:max(start, stop)] = given
            else:
                places = range(start, stop, step)
                if len(given) != len(places):
                    raise ValueError(
                        "attempt to assign array of size %d to extended slice of size %d"
                        % (len(given), len(places))
                    )
                for place, item in zip(places, given):
                    items[place] = item
            _changed(self)
            return
        try:
            _items(self)[_index(index)] = _check(_code(self), value)
        except IndexError:
            raise IndexError("array assignment index out of range") from None
        _changed(self)

    def __delitem__(self, index):
        items = _items(self)
        if isinstance(index, slice):
            start, stop, step = index.indices(len(items))
            places = range(start, stop, step)
            # Not even an empty slice while its bytes are held.
            _resizable(self)
            if places:
                low, high = min(places[0], places[-1]), max(places[0], places[-1])
                del items[low:high + 1:abs(step)]
        else:
            place = _index(index)
            if not -len(items) <= place < len(items):
                raise IndexError("array assignment index out of range")
            _resizable(self)
            del items[place]
        _changed(self)

    # Arrays are compared item by item, whatever their type codes; an
    # array and what is no array are not compared.
    def __eq__(self, other):
        if not isinstance(other, array):
            return NotImplemented
        return _items(self) == _items(other)

    def __ne__(self, other):
        if not isinstance(other, array):
            return NotImplemented
        return _items(self) != _items(other)

    def __lt__(self, other):
        if not isinstance(other, array):
            return NotImplemented
        return _items(self) < _items(other)

    def __le__(self, other):
        if not isinstance(other, array):
            return NotImplemented
        return _items(self) <= _items(other)

    def __gt__(self, other):
        if not isinstance(other, array):
            return NotImplemented
        return _items(self) > _items(other)

    def __ge__(self, other):
        if not isinstance(other, array):
            return NotImplemented
        return _items(self) >= _items(other)

    __hash__ = None

    def __add__(self, other):
        if not isinstance(other, array):
            raise TypeError("can only append array (not \"%s\") to array" % type(other).__name__)
        if _code(other) != _code(self):
            raise TypeError("bad argument type for built-in operation")
        result = array(_code(self))
        _set_items(result, _items(self) + _items(other))
        return result

    def __iadd__(self, other):
        if not isinstance(other, array):
            raise TypeError(
                "can only extend array with array (not \"%s\")" % type(other).__name__
            )
        array.extend(self, other)
        return self

    def __mul__(self, n):
        n = _times(n)
        result = array(_code(self))
        _set_items(result, _items(self) * n)
        return result

    __rmul__ = __mul__

    def __imul__(self, n):
        # The count first: asking for it may change the array.
        n = _times(n)
        items = _items(self)
        _sized(self, len(items) * max(n, 0))
        items[:] = items * n
        _changed(self)
        return self

    def buffer_info(self):
        # Where its items are has no meaning here: a number that is the
        # array's own while it lives, and how many there are.
        return id(self), len(_items(self))

    def __radd__(self, other):
        # bytes + array: the bytes, then the array's own.
        if isinstance(other, (bytes, bytearray)):
            return other + array.tobytes(self)
        return NotImplemented

    def __repr__(self):
        items = _items(self)
        if not items:
            return "%s(%r)" % (type(self).__name__, _code(self))
        return "%s(%r, %r)" % (type(self).__name__, _code(self), items)

    # A copy is an array, whatever class the copied one is of, as in
    # CPython.
    def __copy__(self):
        return array(_code(self), self)

    def __deepcopy__(self, *memo):
        if len(memo) != 1:
            raise TypeError(
                "array.__deepcopy__() takes exactly one argument (%d given)" % len(memo)
            )
        return array(_code(self), self)

    def __reduce_ex__(self, protocol):
        # What it is made of again, as CPython says it: for the protocols
        # that keep no bytes its type code and items, else its bytes in
        # this machine's format, read back by `_array_reconstructor`
        # wherever it is loaded. The state is what an object of a class
        # deriving from this one keeps besides.
        state = None if type(self) is array else dict(vars(self))
        code = _code(self)
        if protocol < 3:
            return type(self), (code, list(_items(self))), state
        return (
            _array_reconstructor,
            (type(self), code, _machine(code), array.tobytes(self)),
            state,
        )


ArrayType = array


# The machine formats an array's bytes are pickled in, as CPython numbers
# them: what `struct` reads one item of each with, and whether it is a
# whole number. 18 to 21 are the formats of the character codes u and w.
_FORMATS = {
    0: ("<B", True),
    1: ("<b", True),
    2: ("<H", True),
    3: (">H", True),
    4: ("<h", True),
    5: (">h", True),
    6: ("<I", True),
    7: (">I", True),
    8: ("<i", True),
    9: (">i", True),
    10: ("<Q", True),
    11: (">Q", True),
    12: ("<q", True),
    13: (">q", True),
    14: ("<f", False),
    15: (">f", False),
    16: ("<d", False),
    17: (">d", False),
}


def _machine(code):
    # The machine format an item of `code` has on this machine.
    order = 0 if sys.byteorder == "little" else 1
    size = _SIZES[code]
    if code in "fd":
        return (14 if size == 4 else 16) + order
    if size == 1:
        return 1 if code in _SIGNED else 0
    first = {2: 2, 4: 6, 8: 10}[size]
    return first + (2 if code in _SIGNED else 0) + order


def _array_reconstructor(arraytype, typecode, mformat_code, items):
    # An array of `arraytype` made from bytes pickled in machine format
    # `mformat_code`, as CPython makes it: of `typecode` where that is
    # the format's on this machine; else whole numbers become the last
    # type code of their size and sign here, and floats keep `typecode`.
    if not isinstance(arraytype, type):
        raise TypeError("first argument must be a type object, not %s" % _name(arraytype))
    if not issubclass(arraytype, array):
        raise TypeError("%s is not a subtype of array.array" % arraytype.__name__)
    if not isinstance(typecode, str) or len(typecode) != 1 or typecode not in typecodes:
        raise ValueError("second argument must be a valid type code")
    if not isinstance(mformat_code, int) or not 0 <= mformat_code <= 21:
        raise ValueError("third argument must be a valid machine format code.")
    if not isinstance(items, bytes):
        raise TypeError("fourth argument should be bytes, not %s" % _name(items))
    if typecode not in ("u", "w") and mformat_code == _machine(typecode):
        return array.__new__(arraytype, typecode, items)
    if mformat_code not in _FORMATS:
        raise NotImplementedError(
            "array machine format %d (of the character codes u and w) is not implemented here"
            % mformat_code
        )
    form, whole = _FORMATS[mformat_code]
    size = struct.calcsize(form)
    if len(items) % size:
        raise ValueError("bytes length not a multiple of item size")
    values = [value for (value,) in struct.iter_unpack(form, items)]
    if whole:
        signed = form[1].islower()
        for code in "bBhHiIlLqQ":
            if _SIZES[code] == size and (code in _SIGNED) == signed:
                typecode = code
    return array.__new__(arraytype, typecode, values)
