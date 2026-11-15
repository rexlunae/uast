"""memoryview: a view of the bytes another object holds.

A view keeps the object and which of its bytes it is of (where they
start, how far apart they are and how many), so a view of a bytearray
changes it and sees it change, and a slice of a view is a view of the
same object. One item is one byte: the formats are 'B', 'b' and 'c',
which is all `bytes` and `bytearray` hold.
"""

_RELEASED = 'operation forbidden on released memoryview object'
_FORMATS = ('B', 'b', 'c')


def _name(value):
    return type(value).__name__


def _span(start, stop, step):
    # How many places a slice's `indices` go through.
    if step > 0:
        return max(0, (stop - start + step - 1) // step)
    return max(0, (start - stop - step - 1) // -step)


class memoryview:
    def __init__(self, *given, **named):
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
        elif isinstance(source, (bytes, bytearray)):
            self._object = source
            self._start = 0
            self._step = 1
            self._count = len(source)
            self._fixed = isinstance(source, bytes)
        elif _name(source) == 'array' and hasattr(source, 'typecode'):
            raise NotImplementedError('memoryview of an array')
        else:
            raise TypeError("memoryview: a bytes-like object is required, not '%s'" % _name(source))

    def _live(self):
        if self._released:
            raise ValueError(_RELEASED)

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
        if isinstance(index, tuple) and all(isinstance(one, int) for one in index):
            if not index:
                raise NotImplementedError('sub-views are not implemented')
            if len(index) > 1:
                raise TypeError('cannot index 1-dimension view with %d-element tuple' % len(index))
            index = index[0]
        elif isinstance(index, tuple) and all(isinstance(one, slice) for one in index):
            raise NotImplementedError('multi-dimensional slicing is not implemented')
        if not isinstance(index, int):
            raise TypeError('memoryview: invalid slice key')
        if not -self._count <= index < self._count:
            raise IndexError('index out of bounds on dimension 1')
        if index < 0:
            index += self._count
        return self._start + index * self._step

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
        if not isinstance(item, int):
            raise TypeError("memoryview: invalid type for format '%s'" % self._format)
        low = -128 if self._format == 'b' else 0
        if not low <= item < low + 256:
            raise ValueError("memoryview: invalid value for format '%s'" % self._format)
        return item & 255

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
        if self._step == 1:
            return bytes(self._object[self._start:self._start + self._count])
        return bytes([self._object[self._start + n * self._step] for n in range(self._count)])

    def __len__(self):
        self._live()
        return self._count

    def __getitem__(self, index):
        self._live()
        if isinstance(index, slice):
            return self._part(index)
        return self._item(self._object[self._at(index)])

    def __setitem__(self, index, value):
        self._live()
        if self._fixed:
            raise TypeError('cannot modify read-only memory')
        if not isinstance(index, slice):
            self._object[self._at(index)] = self._byte(value)
            return
        if not isinstance(value, (bytes, bytearray, memoryview)):
            raise TypeError("a bytes-like object is required, not '%s'" % _name(value))
        part = self._part(index)
        values = bytes(value)
        if len(values) != part._count:
            raise ValueError('memoryview assignment: lvalue and rvalue have different structures')
        for n, byte in enumerate(values):
            self._object[part._start + n * part._step] = byte

    def __delitem__(self, index):
        raise TypeError('cannot delete memory')

    def __iter__(self):
        return iter(self.tolist())

    def __contains__(self, item):
        return item in self.tolist()

    def __eq__(self, other):
        if self is other:
            return True
        if isinstance(other, memoryview):
            if self._released or other._released:
                return False
            return bytes(self) == bytes(other)
        if isinstance(other, (bytes, bytearray)):
            return not self._released and bytes(self) == bytes(other)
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
        self._released = True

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
