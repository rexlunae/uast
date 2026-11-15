"""bytearray: bytes that can change, kept as a list of their values.

What it does not define itself it does as the bytes it holds now, giving
bytes where Python's would give a bytearray.
"""


def _values(source):
    if isinstance(source, bytearray):
        return list(source._b)
    if isinstance(source, (bytes, list, tuple)):
        out = list(source)
    else:
        out = list(bytes(source))
    for v in out:
        if not isinstance(v, int) or not 0 <= v < 256:
            raise ValueError('byte must be in range(0, 256)')
    return out


def _byte(v):
    if not isinstance(v, int):
        raise TypeError("'%s' object cannot be interpreted as an integer" % type(v).__name__)
    if not 0 <= v < 256:
        raise ValueError('byte must be in range(0, 256)')
    return v


class bytearray:
    def __init__(self, source=None, encoding=None, errors='strict'):
        if source is None:
            self._b = []
        elif isinstance(source, str):
            if encoding is None:
                raise TypeError('string argument without an encoding')
            self._b = list(source.encode(encoding, errors))
        elif isinstance(source, int) and not isinstance(source, bool):
            if source < 0:
                raise ValueError('negative count')
            self._b = [0] * source
        else:
            self._b = _values(source)

    @classmethod
    def fromhex(cls, text):
        return cls(bytes.fromhex(text))

    def __bytes__(self):
        return bytes(self._b)

    def __len__(self):
        return len(self._b)

    def __iter__(self):
        return iter(self._b)

    def __contains__(self, item):
        if isinstance(item, int):
            return item in self._b
        return bytes(item) in bytes(self._b)

    def __getitem__(self, index):
        if isinstance(index, slice):
            return bytearray(self._b[index])
        return self._b[index]

    def __setitem__(self, index, value):
        if isinstance(index, slice):
            self._b[index] = _values(value)
        else:
            self._b[index] = _byte(value)

    def __delitem__(self, index):
        del self._b[index]

    def __eq__(self, other):
        if isinstance(other, bytearray):
            return self._b == other._b
        if isinstance(other, bytes):
            return bytes(self._b) == other
        return NotImplemented

    def __ne__(self, other):
        result = self.__eq__(other)
        if result is NotImplemented:
            return result
        return not result

    def __lt__(self, other):
        return bytes(self._b) < bytes(other)

    def __le__(self, other):
        return bytes(self._b) <= bytes(other)

    def __gt__(self, other):
        return bytes(self._b) > bytes(other)

    def __ge__(self, other):
        return bytes(self._b) >= bytes(other)

    __hash__ = None

    def __add__(self, other):
        return bytearray(self._b + _values(other))

    def __radd__(self, other):
        return bytes(other) + bytes(self._b)

    def __iadd__(self, other):
        self._b.extend(_values(other))
        return self

    def __mul__(self, n):
        return bytearray(self._b * n)

    __rmul__ = __mul__

    def __imul__(self, n):
        self._b *= n
        return self

    def __repr__(self):
        return 'bytearray(%r)' % (bytes(self._b),)

    __str__ = __repr__

    def append(self, value):
        self._b.append(_byte(value))

    def extend(self, values):
        self._b.extend(_values(values))

    def insert(self, index, value):
        self._b.insert(index, _byte(value))

    def pop(self, index=-1):
        return self._b.pop(index)

    def remove(self, value):
        self._b.remove(value)

    def clear(self):
        self._b.clear()

    def reverse(self):
        self._b.reverse()

    def copy(self):
        return bytearray(self._b)

    def decode(self, encoding='utf-8', errors='strict'):
        return bytes(self._b).decode(encoding, errors)

    def hex(self, *args):
        return bytes(self._b).hex(*args)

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
        return getattr(bytes(self._b), name)(*given)

    def __getattr__(self, name):
        # The methods of bytes, run on the bytes this holds now, giving a
        # bytearray where they give bytes.
        found = getattr(bytes(self._b), name)
        if not callable(found):
            return found

        def run(*args, **kwargs):
            return _wrap(found(*args, **kwargs))
        return run


def _wrap(result):
    if isinstance(result, bytes):
        return bytearray(result)
    if isinstance(result, list):
        return [_wrap(r) for r in result]
    if isinstance(result, tuple):
        return tuple(_wrap(r) for r in result)
    return result
