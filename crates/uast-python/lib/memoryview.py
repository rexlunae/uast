"""memoryview: a view of the bytes another object holds.

A view keeps the object and which of its bytes it is of (where they
start, how far apart they are and how many), so a view of a bytearray
changes it and sees it change, and a slice of a view is a view of the
same object. One item is one byte: the formats are 'B', 'b' and 'c',
which is all `bytes` and `bytearray` hold.

The bytes are read from what holds them, the bytes themselves or a
bytearray's own values: what a class deriving from either says of its
length and its items is not asked.

Until it is released or freed, a view holds the bytes of what it is a
view of, as CPython's does: a bytearray may not change its size
meanwhile. A view whose own bytes are held (a search going through it)
may not be released.
"""

import operator
from _zlib import changed as _changed
from _zlib import exports as _exports
from _zlib import hold as _hold
from _zlib import let_go as _let_go
from _zlib import items as _items
from _zlib import held as _held

_RELEASED = 'operation forbidden on released memoryview object'
_FORMATS = ('B', 'b', 'c')


def _name(value):
    return type(value).__name__


def _whole(value):
    # The whole number a value is as an index (an int, the int an object
    # of a class deriving from int keeps whatever the class makes of
    # `int()` of it, or what its `__index__` gives), or None for what is
    # none.
    if isinstance(value, int) or hasattr(type(value), '__index__'):
        return operator.index(value)
    return None


def _span(start, stop, step):
    # How many places a slice's `indices` go through.
    if step > 0:
        return max(0, (stop - start + step - 1) // step)
    return max(0, (start - stop - step - 1) // -step)


class memory_iterator:
    """The items of a view, each read from it when it is asked for."""

    def __init__(self, view):
        self._view = view
        self._count = view._count
        self._next = 0

    def __iter__(self):
        return self

    def __next__(self):
        if self._view is None or self._next >= self._count:
            self._view = None
            raise StopIteration
        item = self._view[self._next]
        self._next += 1
        return item


class memoryview:
    # Whether the view was made. A view is made once: calling __init__
    # on it again does nothing, as in CPython, whose views have none.
    _made = False

    def __init__(self, *given, **named):
        if self._made:
            return
        count = len(given) + len(named)
        if count > 1:
            raise TypeError('memoryview() takes at most 1 argument (%d given)' % count)
        if given:
            source = given[0]
        elif 'object' in named:
            source = named['object']
        else:
            raise TypeError("memoryview() missing required argument 'object' (pos 1)")
        self._released = False
        self._format = 'B'
        if isinstance(source, memoryview):
            source._live()
            self._object = source._object
            self._start = source._start
            self._step = source._step
            self._count = source._count
            self._fixed = source._fixed
            self._format = source._format
            self._bytes = source._bytes
        elif isinstance(source, (bytes, bytearray)):
            self._object = source
            self._start = 0
            self._step = 1
            self._fixed = isinstance(source, bytes)
            self._bytes = _held(source) if self._fixed else None
            self._count = len(self._values())
        elif _name(source) == 'array' and hasattr(source, 'typecode'):
            raise NotImplementedError('memoryview of an array')
        else:
            raise TypeError("memoryview: a bytes-like object is required, not '%s'" % _name(source))
        _hold(self, self._object)
        self._made = True

    def _live(self):
        if self._released:
            raise ValueError(_RELEASED)

    def _values(self):
        # The values this is a view of, as what holds them holds them
        # now: bytes, which never change, or a bytearray's own list.
        if self._bytes is not None:
            return self._bytes
        return _items(self._object)

    def _part(self, part):
        # The view of the items the slice `part` takes of this one.
        start, stop, step = part.indices(self._count)
        view = memoryview(self)
        view._start = self._start + start * self._step
        view._step = self._step * step
        view._count = _span(start, stop, step)
        return view

    def _at(self, index):
        # Where in the object the item at `index` is. A view has one
        # dimension, so a tuple that indexes it is of one index.
        if isinstance(index, tuple):
            if all(isinstance(one, slice) for one in index) and index:
                raise NotImplementedError('multi-dimensional slicing is not implemented')
            places = [_whole(one) for one in index]
            if None in places:
                raise TypeError('memoryview: invalid slice key')
            if not places:
                raise NotImplementedError('sub-views are not implemented')
            if len(places) > 1:
                raise TypeError('cannot index 1-dimension view with %d-element tuple' % len(places))
            place = places[0]
        else:
            place = _whole(index)
            if place is None:
                raise TypeError('memoryview: invalid slice key')
        if not -self._count <= place < self._count:
            raise IndexError('index out of bounds on dimension 1')
        if place < 0:
            place += self._count
        return self._start + place * self._step

    def _item(self, byte):
        if self._format == 'c':
            return bytes([byte])
        if self._format == 'b' and byte > 127:
            return byte - 256
        return byte

    def _byte(self, item):
        if self._format == 'c':
            if not isinstance(item, bytes):
                raise TypeError("memoryview: invalid type for format 'c'")
            if len(item) != 1:
                raise ValueError("memoryview: invalid value for format 'c'")
            return item[0]
        try:
            whole = _whole(item)
        except TypeError:
            whole = None
        if whole is None:
            raise TypeError("memoryview: invalid type for format '%s'" % self._format)
        low = -128 if self._format == 'b' else 0
        if not low <= whole < low + 256:
            raise ValueError("memoryview: invalid value for format '%s'" % self._format)
        return whole & 255

    def _read(self):
        # The bytes, for what reads a buffer as one run of them, which a
        # view that steps over bytes is not. bytes(), bytearray() and the
        # view's own methods gather the bytes of any view.
        self._live()
        if not self.contiguous:
            raise BufferError('memoryview: underlying buffer is not C-contiguous')
        return bytes(self)

    def __bytes__(self):
        self._live()
        values = self._values()
        if self._step == 1:
            return bytes(values[self._start:self._start + self._count])
        return bytes([values[self._start + n * self._step] for n in range(self._count)])

    def __len__(self):
        self._live()
        return self._count

    def __getitem__(self, index):
        self._live()
        if isinstance(index, slice):
            return self._part(index)
        return self._item(self._values()[self._at(index)])

    def __setitem__(self, index, value):
        self._live()
        if self._fixed:
            raise TypeError('cannot modify read-only memory')
        values = self._values()
        if not isinstance(index, slice):
            values[self._at(index)] = self._byte(value)
            _changed(self._object)
            return
        # What a slice is set to is a buffer of items of the same kind
        # and number, read before any is written: it may be of the same
        # bytes.
        if isinstance(value, memoryview):
            given, format = bytes(value), value._format
        elif isinstance(value, (bytes, bytearray)):
            given, format = _held(value), 'B'
        else:
            raise TypeError("a bytes-like object is required, not '%s'" % _name(value))
        part = self._part(index)
        if format != self._format or len(given) != part._count:
            raise ValueError('memoryview assignment: lvalue and rvalue have different structures')
        for n, byte in enumerate(given):
            values[part._start + n * part._step] = byte
        _changed(self._object)

    def __delitem__(self, index):
        raise TypeError('cannot delete memory')

    def __iter__(self):
        self._live()
        return memory_iterator(self)

    def __contains__(self, item):
        return item in self.tolist()

    def __eq__(self, other):
        # Equal views have equal items: a signed byte of -1 is not an
        # unsigned one of 255, and a character is no number. Bytes and a
        # bytearray are compared as the unsigned bytes they hold.
        if self is other:
            return True
        if isinstance(other, memoryview):
            if self._released or other._released:
                return False
            if self._format == other._format:
                return bytes(self) == bytes(other)
            return self.tolist() == other.tolist()
        if isinstance(other, (bytes, bytearray)):
            if self._released:
                return False
            if self._format == 'B':
                return bytes(self) == _held(other)
            return self.tolist() == list(_held(other))
        return NotImplemented

    def __ne__(self, other):
        result = self.__eq__(other)
        if result is NotImplemented:
            return result
        return not result

    def __radd__(self, other):
        # Bytes and a bytearray take a buffer of one run of bytes after
        # them; a view takes nothing after it.
        if isinstance(other, (bytes, bytearray)) and not self._released and self.contiguous:
            return other + bytes(self)
        return NotImplemented

    def __hash__(self):
        self._live()
        if not self._fixed:
            raise ValueError('cannot hash writable memoryview object')
        # What it is a view of must itself have a hash: a view of a
        # bytearray that may not be written through has none.
        hash(self._object)
        return hash(bytes(self))

    def __reduce_ex__(self, protocol):
        raise TypeError('cannot pickle memoryview objects')

    def __repr__(self):
        if self._released:
            return '<released memory at 0x%x>' % id(self)
        return '<memory at 0x%x>' % id(self)

    def __enter__(self):
        self._live()
        return self

    def __exit__(self, *exc):
        self.release()
        return False

    def release(self):
        held = _exports(self)
        if held:
            raise BufferError('memoryview has %d exported buffer%s' % (held, '' if held == 1 else 's'))
        self._released = True
        _let_go(self)

    def tobytes(self, order='C'):
        return bytes(self)

    def tolist(self):
        return [self._item(byte) for byte in bytes(self)]

    def hex(self, *separated):
        return bytes(self).hex(*separated)

    def toreadonly(self):
        view = memoryview(self)
        view._fixed = True
        return view

    def cast(self, format, shape=None):
        self._live()
        if not self.contiguous:
            raise TypeError('memoryview: casts are restricted to C-contiguous views')
        if format not in _FORMATS or shape is not None:
            raise NotImplementedError('memoryview.cast to items of more than a byte, or to a shape')
        view = memoryview(self)
        view._format = format
        return view

    @property
    def obj(self):
        self._live()
        return self._object

    @property
    def nbytes(self):
        self._live()
        return self._count

    @property
    def readonly(self):
        self._live()
        return self._fixed

    @property
    def format(self):
        self._live()
        return self._format

    @property
    def itemsize(self):
        self._live()
        return 1

    @property
    def ndim(self):
        self._live()
        return 1

    @property
    def shape(self):
        self._live()
        return (self._count,)

    @property
    def strides(self):
        self._live()
        return (self._step,)

    @property
    def suboffsets(self):
        self._live()
        return ()

    @property
    def contiguous(self):
        # One run of bytes: next to each other, or only one.
        self._live()
        return self._step == 1 or self._count == 1

    c_contiguous = contiguous
    f_contiguous = contiguous
