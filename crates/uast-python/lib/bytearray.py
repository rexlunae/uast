"""bytearray: bytes that can change, kept as a list of their values.

What it does not define itself it does as the bytes it holds now, giving
a bytearray where bytes would give bytes. What it takes beside it (`+`,
`in`, a comparison) is a buffer of bytes, read as every other reader of
one reads it; what it is made of, extended with or has a slice set to
may also be an iterable of whole numbers.
"""

import operator
import sys
from _zlib import changed as _changed
from _zlib import exports as _exports
from _zlib import items as _items
from _zlib import set_items as _set_items
from _zlib import held as _held

_UNSET = object()
_HELD = 'Existing exports of data: object cannot be re-sized'


def _resizable(buffer):
    # A bytearray may not change its size while anything holds its bytes
    # (a view, a search going through them): CPython's would move them.
    if _exports(buffer):
        raise BufferError(_HELD)


def _sized(buffer, size):
    # The bytearray is to hold `size` bytes, which may be as many as it
    # holds: that it may do while its bytes are held.
    if size != len(_items(buffer)):
        _resizable(buffer)


def _name(value):
    return type(value).__name__


def _buffer(value):
    # The bytes a buffer holds as one run; None for what is no buffer,
    # and for a view that steps over bytes, which holds no one run.
    try:
        return _held(value)
    except (TypeError, BufferError):
        return None


def _whole(value):
    # The whole number a value is as an index (an int, the int an object
    # of a class deriving from int keeps, or what its `__index__` gives),
    # or None for what is none.
    if isinstance(value, int) or hasattr(type(value), '__index__'):
        return operator.index(value)
    return None


def _index(value):
    whole = _whole(value)
    if whole is None:
        raise TypeError("'%s' object cannot be interpreted as an integer" % _name(value))
    return whole


def _plain(start, stop, step):
    # The slice by plain whole numbers that takes the places a slice's
    # `indices` gave, which is what a list is sliced by. Going down,
    # `indices` gives -1 for before the first, which a slice would take
    # as the last.
    if step < 0:
        if start < 0:
            return slice(0, 0, step)
        if stop < 0:
            stop = None
    return slice(start, stop, step)


def _byte(value):
    whole = _index(value)
    if not 0 <= whole < 256:
        raise ValueError('byte must be in range(0, 256)')
    return whole


def _made(source):
    # The values bytearray(source) holds: as many zeros as a whole
    # number says, the bytes of a buffer, or the values of an iterable.
    if isinstance(source, bytearray):
        return list(_items(source))
    if isinstance(source, memoryview):
        return list(bytes(source))
    try:
        count = _whole(source)
    except TypeError:
        # What cannot say which number it is is made of its values, if
        # it has any.
        count = None
    if count is not None:
        if count < 0:
            raise ValueError('negative count')
        return [0] * count
    held = _buffer(source)
    if held is not None:
        return list(held)
    try:
        values = iter(source)
    except TypeError:
        raise TypeError("cannot convert '%s' object to bytearray" % _name(source)) from None
    return [_byte(value) for value in values]


def _of(values):
    # A bytearray of values known to be bytes' values.
    made = bytearray()
    _set_items(made, values)
    return made


_PLAIN = (str, bytes, int, bool, float, complex, list, tuple, dict, set, frozenset, range, slice,
          type(None))


# What a class has under a name it says nothing under: a method can be
# None, which is a class saying that its objects are not to be asked.
_NONE = object()


def _library(method, name):
    # Whether `method` is what one of the library's own buffers (a view,
    # an array) has under `name`. Those are there so that bytes take such
    # a buffer after `+`; CPython's have no side of their own to ask.
    if method is getattr(memoryview, name, _NONE):
        return True
    array = sys.modules.get('array')
    return array is not None and method is getattr(array.array, name, _NONE)


def _reflected(other, name, value):
    # What `other` says, from its own side, an operator with `value`
    # before it gives: asked before a bytearray says what it makes of
    # `other`, as CPython asks. NotImplemented when it is of a plain type,
    # or its class says nothing of its own.
    kind = type(other)
    if kind in _PLAIN or kind is bytearray:
        return NotImplemented
    try:
        method = getattr(kind, name, _NONE)
    except Exception:
        return NotImplemented
    if method is _NONE:
        if name == '__rmul__' and getattr(kind, '__mul__', _NONE) is not _NONE:
            # A class deriving from a sequence that says what it is
            # multiplied by is asked first all the same, and what it
            # derives from repeats it by the number `value` is.
            for base in (str, bytes, list, tuple):
                if isinstance(other, base):
                    return base.__mul__(other, _index(value))
        return NotImplemented
    if _library(method, name):
        return NotImplemented
    if method is getattr(bytearray, name):
        # A class deriving from bytearray that says nothing of its own
        # from this side. One that says what it is multiplied by is still
        # asked first, and what it derives from repeats it by the number
        # `value` is; any other is a count or a buffer like the rest.
        if name == '__rmul__' and kind.__mul__ is not bytearray.__mul__:
            return _of(_items(other) * _index(value))
        return NotImplemented
    return method(other, value)


def _says(kind, name):
    # Whether a class deriving from a plain sequence says the method
    # `name` itself.
    return kind not in _PLAIN and getattr(kind, name, _NONE) is not _NONE


def _own(kind, *names):
    # Whether a class deriving from bytearray says any of the methods
    # `names` itself. One that does has its operator asked as a number's
    # is, by CPython's rules for a class the program wrote: what stands
    # before answers, and what stands after only when its class derives
    # from the first and says otherwise.
    return kind is not bytearray and any(
        getattr(kind, name) is not getattr(bytearray, name) for name in names)


def _deeper(value, other, name):
    # The method `name` of `other`'s class, when that derives from
    # `value`'s and says it anew: it is asked before `value` is, by the
    # evaluator for `*` and `+`, and here for `*=`. `_NONE` for any other.
    kind = type(other)
    mine = type(value)
    if kind is not mine and isinstance(other, mine):
        method = getattr(kind, name, _NONE)
        if method is not _NONE and method is not getattr(mine, name, _NONE):
            return method
    return _NONE


def _number(value):
    return isinstance(value, (int, float)) or any(
        hasattr(type(value), name) for name in ('__index__', '__int__', '__float__'))


class bytearray:
    # Its bytes are a list of their values (`_items`, `_set_items`), and
    # each place that changes them in place says so (`_changed`): what
    # goes through them a piece at a time (`re.finditer`) reads them
    # again only then. Neither is an attribute of the bytearray, so a
    # class deriving from this one has every name for its own, and is
    # not asked when its bytes are read or changed. While anything holds
    # its bytes (`_exports`: a view, a search going through them), it
    # may not change its size.

    def __init__(self, *given, **named):
        count = len(given) + len(named)
        if count > 3:
            raise TypeError('bytearray() takes at most 3 arguments (%d given)' % count)
        source, encoding, errors = (given + (_UNSET, _UNSET, _UNSET))[:3]
        for place, name in enumerate(('source', 'encoding', 'errors')[:len(given)]):
            if name in named:
                raise TypeError("argument for bytearray() given by name ('%s') and position (%d)"
                                % (name, place + 1))
        for name in named:
            if name not in ('source', 'encoding', 'errors'):
                raise TypeError("bytearray() got an unexpected keyword argument '%s'" % name)
        source = named.get('source', source)
        encoding = named.get('encoding', encoding)
        errors = named.get('errors', errors)
        # Made again, it is emptied first of all.
        _sized(self, 0)
        if isinstance(source, str):
            if encoding is _UNSET:
                raise TypeError('string argument without an encoding')
            values = list(source.encode(encoding, 'strict' if errors is _UNSET else errors))
        elif encoding is not _UNSET:
            raise TypeError('encoding without a string argument')
        elif errors is not _UNSET:
            raise TypeError('errors without a string argument')
        elif source is _UNSET:
            values = []
        else:
            values = _made(source)
        _sized(self, len(values))
        _set_items(self, values)

    @classmethod
    def fromhex(cls, text):
        return cls(bytes.fromhex(text))

    def __bytes__(self):
        return bytes(_items(self))

    def __len__(self):
        return len(_items(self))

    def __iter__(self):
        return iter(_items(self))

    def __contains__(self, item):
        # A whole number is looked for as one byte; what cannot say which
        # number it is, however it fails to, is looked for as a buffer.
        try:
            whole = _whole(item)
        except Exception:
            whole = None
        if whole is not None:
            return _byte(whole) in _items(self)
        return _held(item) in bytes(_items(self))

    def _place(self, index):
        # Where in the values the item at `index` is.
        place = _whole(index)
        if place is None:
            raise TypeError('bytearray indices must be integers or slices, not %s' % _name(index))
        if not -len(_items(self)) <= place < len(_items(self)):
            raise IndexError('bytearray index out of range')
        return place

    def __getitem__(self, index):
        if isinstance(index, slice):
            return _of(_items(self)[_plain(*index.indices(len(_items(self))))])
        return _items(self)[self._place(index)]

    def __setitem__(self, index, value):
        if not isinstance(index, slice):
            # What the index is comes first, then the byte, and only then
            # whether there is such a place.
            place = _whole(index)
            if place is None:
                raise TypeError('bytearray indices must be integers or slices, not %s' % _name(index))
            byte = _byte(value)
            _items(self)[self._place(place)] = byte
            _changed(self)
            return
        # A slice's bounds are read before the value is looked at.
        start, stop, step = index.indices(len(_items(self)))
        if isinstance(value, bytearray) and value is not self:
            values = list(_items(value))
        elif isinstance(value, str) or _number(value):
            raise TypeError('can assign only bytes, buffers, or iterables of ints in range(0, 256)')
        else:
            # Anything else is made into bytes first, which may run the
            # program's code and change this bytearray, and then the
            # bounds are read again for the size it has now, as CPython
            # reads them.
            values = _made(value)
            start, stop, step = index.indices(len(_items(self)))
        if step != 1:
            if not values:
                # Nothing put in the places a step picks takes them out,
                # which may not be done while the bytes are held, even of
                # no places.
                _resizable(self)
                del _items(self)[_plain(start, stop, step)]
                _changed(self)
                return
            count = len(range(start, stop, step))
            if count != len(values):
                raise ValueError('attempt to assign bytes of size %d to extended slice of size %d'
                                 % (len(values), count))
        else:
            _sized(self, len(_items(self)) - max(0, stop - start) + len(values))
        _items(self)[_plain(start, stop, step)] = values
        _changed(self)

    def __delitem__(self, index):
        if isinstance(index, slice):
            start, stop, step = index.indices(len(_items(self)))
            if step == 1:
                _sized(self, len(_items(self)) - max(0, stop - start))
            else:
                _resizable(self)
            del _items(self)[_plain(start, stop, step)]
        else:
            place = self._place(index)
            _resizable(self)
            del _items(self)[place]
        _changed(self)

    def __eq__(self, other):
        if isinstance(other, bytearray):
            return _items(self) == _items(other)
        # A view compares itself, however its bytes lie.
        if isinstance(other, memoryview):
            return NotImplemented
        held = _buffer(other)
        if held is None:
            return NotImplemented
        return bytes(_items(self)) == held

    def __ne__(self, other):
        result = self.__eq__(other)
        if result is NotImplemented:
            return result
        return not result

    def _ordered(self, other, order):
        held = _buffer(other)
        if held is None:
            return NotImplemented
        return order(bytes(_items(self)), held)

    def __lt__(self, other):
        return self._ordered(other, lambda a, b: a < b)

    def __le__(self, other):
        return self._ordered(other, lambda a, b: a <= b)

    def __gt__(self, other):
        return self._ordered(other, lambda a, b: a > b)

    def __ge__(self, other):
        return self._ordered(other, lambda a, b: a >= b)

    __hash__ = None

    def _after(self, other):
        # The values of what is put after this with `+`: a buffer's.
        held = _buffer(other)
        if held is None:
            raise TypeError("can't concat %s to %s" % (_name(other), _name(self)))
        return list(held)

    def __add__(self, other):
        # What is added says first what the sum is, if its class says:
        # even a buffer. A class that says something of `+` itself has
        # this as what its own `+` comes to, which asks nothing; and what
        # is of a class deriving from this one's that says its side anew
        # was asked before this.
        if not _own(type(self), '__add__', '__radd__') and _deeper(self, other, '__radd__') is _NONE:
            result = _reflected(other, '__radd__', self)
            if result is not NotImplemented:
                return result
        return _of(_items(self) + self._after(other))

    def __radd__(self, other):
        # Bytes take a bytearray after them, and stay bytes.
        if isinstance(other, bytes):
            return bytes(other) + bytes(_items(self))
        return NotImplemented

    def __iadd__(self, other):
        if other is self and _items(self):
            # It is read as a buffer while it is made longer.
            raise BufferError(_HELD)
        if type(self) is bytearray:
            # Only a bytearray itself asks what is added first; an object
            # of a class deriving from it is made longer at once.
            result = _reflected(other, '__radd__', self)
            if result is not NotImplemented:
                return result
        after = self._after(other)
        _sized(self, len(_items(self)) + len(after))
        _items(self).extend(after)
        _changed(self)
        return self

    def _times(self, count):
        whole = _whole(count)
        if whole is None:
            raise TypeError("can't multiply sequence by non-int of type '%s'" % _name(count))
        return _items(self) * whole

    def __mul__(self, count):
        if _own(type(self), '__mul__', '__rmul__'):
            # This is what the class's own `*` comes to, and takes only
            # a count.
            return _of(_items(self) * _index(count))
        # What is multiplied by says first what the product is, if its
        # class says: even a count. What is of a class deriving from this
        # one's that says its side anew was asked before this.
        if _deeper(self, count, '__rmul__') is _NONE:
            result = _reflected(count, '__rmul__', self)
            if result is not NotImplemented:
                return result
        return _of(self._times(count))

    def __rmul__(self, count):
        kind = type(count)
        if type(self).__mul__ is not bytearray.__mul__:
            # A class that says what it is multiplied by is asked from
            # this side before what stands in front, and what it derives
            # from takes only a count there.
            return _of(_items(self) * _index(count))
        if isinstance(count, (str, bytes, list, tuple)) and not _says(kind, '__mul__'):
            # A sequence in front was asked first: it is repeated by the
            # number this is, and cannot be multiplied by what is none.
            # One of a class that says what it is multiplied by has
            # answered already, and is a count here or nothing.
            if _says(kind, '__rmul__'):
                # Its class says the other side of `*`, so that its own
                # is asked as a number's is, and takes only a count.
                return count * _index(self)
            whole = _whole(self)
            if whole is None:
                raise TypeError("can't multiply sequence by non-int of type '%s'" % _name(self))
            return count * whole
        whole = _whole(count)
        if whole is None:
            raise TypeError("can't multiply sequence by non-int of type '%s'" % _name(count))
        return _of(_items(self) * whole)

    def __imul__(self, count):
        kind = type(self)
        if _own(kind, '__mul__', '__rmul__'):
            # A class that says something of `*` itself is not repeated
            # in place: `*=` gives what its `*` gives. Only when that
            # declines, and what is multiplied by does too, is it repeated
            # in place after all. What is multiplied by is asked once:
            # before the class's own `*` when its class derives from this
            # one and says otherwise, and after it if not.
            method = _deeper(self, count, '__rmul__')
            result = NotImplemented if method is _NONE else method(count, self)
            if result is NotImplemented:
                result = kind.__mul__(self, count)
            if result is NotImplemented and method is _NONE and type(count) is not kind:
                result = _reflected(count, '__rmul__', self)
        else:
            result = _reflected(count, '__rmul__', self)
        if result is not NotImplemented:
            return result
        # Whether the size may change is asked before anything is
        # repeated, as CPython asks: a count of 1 changes nothing, and one
        # that makes more bytes than an index reaches is out of memory.
        whole = _whole(count)
        if whole is None:
            raise TypeError("can't multiply sequence by non-int of type '%s'" % _name(count))
        if not -sys.maxsize - 1 <= whole <= sys.maxsize:
            raise OverflowError("cannot fit '%s' into an index-sized integer" % _name(count))
        if whole == 1:
            return self
        size = len(_items(self)) * max(whole, 0)
        if size > sys.maxsize:
            raise MemoryError()
        _sized(self, size)
        # The same list, for what is going through it.
        _items(self)[:] = _items(self) * max(whole, 0)
        _changed(self)
        return self

    def __mod__(self, values):
        return _of(list(bytes(_items(self)) % values))

    def __repr__(self):
        return '%s(%r)' % (_name(self), bytes(_items(self)))

    __str__ = __repr__

    def append(self, value):
        byte = _byte(value)
        _resizable(self)
        _items(self).append(byte)
        _changed(self)

    def extend(self, values):
        if isinstance(values, (bytes, bytearray, memoryview)):
            held = _buffer(values)
            if held is None:
                raise TypeError("can't set bytearray slice from %s" % _name(values))
            _sized(self, len(_items(self)) + len(held))
            _items(self).extend(held)
            _changed(self)
            return
        if isinstance(values, str):
            raise TypeError("expected iterable of integers; got: 'str'")
        held = _buffer(values)
        if held is not None:
            _sized(self, len(_items(self)) + len(held))
            _items(self).extend(held)
            _changed(self)
            return
        try:
            values = iter(values)
        except TypeError:
            raise TypeError("can't extend bytearray with %s" % _name(values)) from None
        # Every value is taken before the bytearray is made longer.
        taken = [_byte(value) for value in values]
        _sized(self, len(_items(self)) + len(taken))
        _items(self).extend(taken)
        _changed(self)

    def insert(self, index, value):
        index = _index(index)
        byte = _byte(value)
        _resizable(self)
        _items(self).insert(index, byte)
        _changed(self)

    def pop(self, index=-1):
        index = _index(index)
        if not _items(self):
            raise IndexError('pop from empty bytearray')
        if not -len(_items(self)) <= index < len(_items(self)):
            raise IndexError('pop index out of range')
        _resizable(self)
        value = _items(self).pop(index)
        _changed(self)
        return value

    def remove(self, value):
        value = _byte(value)
        if value not in _items(self):
            raise ValueError('value not found in bytearray')
        _resizable(self)
        _items(self).remove(value)
        _changed(self)

    def clear(self):
        _sized(self, 0)
        _items(self).clear()
        _changed(self)

    def reverse(self):
        _items(self).reverse()
        _changed(self)

    def copy(self):
        return _of(list(_items(self)))

    def decode(self, encoding='utf-8', errors='strict'):
        return bytes(_items(self)).decode(encoding, errors)

    def hex(self, *args, **named):
        return bytes(_items(self)).hex(*args, **named)

    @staticmethod
    def maketrans(frm, to):
        return bytes.maketrans(frm, to)

    def startswith(self, *given, **named):
        return self._affixed('startswith', given, named)

    def endswith(self, *given, **named):
        return self._affixed('endswith', given, named)

    def _affixed(self, name, given, named):
        # Asked of the bytes it holds now, which take what to look for
        # and where by position only.
        if named:
            raise TypeError('bytearray.%s() takes no keyword arguments' % name)
        return getattr(bytes(_items(self)), name)(*given)

    def __getstate__(self):
        # What an object of a class deriving from this keeps besides its
        # bytes.
        kept = dict(vars(self))
        return kept or None

    def __reduce_ex__(self, protocol):
        # What it is made of again: its bytes, as text of one character
        # a byte for the protocols that keep no bytes, and the state its
        # class says it has.
        state = self.__getstate__()
        held = bytes(_items(self))
        if not held:
            return type(self), (), state
        if protocol < 3:
            return type(self), (held.decode('latin-1'), 'latin-1'), state
        return type(self), (held,), state

    def __reduce__(self):
        return self.__reduce_ex__(2)

    def __getattr__(self, name):
        # The methods of bytes, run on the bytes this holds now, giving a
        # bytearray where they give bytes. Not what a bytearray keeps
        # itself, which one that is not made yet does not have, nor what
        # only a class says of its objects.
        if name.startswith('_'):
            raise AttributeError("'%s' object has no attribute '%s'" % (_name(self), name))
        try:
            found = getattr(bytes(_items(self)), name)
        except AttributeError:
            raise AttributeError("'%s' object has no attribute '%s'" % (_name(self), name)) from None
        if not callable(found):
            return found

        def run(*args, **kwargs):
            return _wrap(found(*args, **kwargs))
        return run


def _wrap(result):
    if isinstance(result, bytes):
        return _of(list(result))
    if isinstance(result, list):
        return [_wrap(r) for r in result]
    if isinstance(result, tuple):
        return tuple(_wrap(r) for r in result)
    return result
