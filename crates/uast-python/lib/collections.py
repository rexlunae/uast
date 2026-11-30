"""Python's collections: namedtuple and OrderedDict (from _collections),
deque and ChainMap, and collections.abc."""

from _collections import namedtuple, OrderedDict


def _namedtuple_base(typename, fields, field_defaults):
    """The class a named tuple type stands for as a base: a tuple class
    with the type's fields, as CPython's namedtuple makes, for a class to
    derive from (`class P(namedtuple("P", "x y")): ...`)."""
    fields = tuple(fields)
    count = len(fields)

    # Each is called as CPython's is, which is written in Python and so
    # refuses what it is given in a Python function's words, under the
    # type's name. A call that gives just what is needed is not looked at
    # further.
    def __new__(_cls, *args, **kwargs):
        if len(args) != count or kwargs:
            args = _bound(typename + ".__new__", 1, fields, field_defaults, args, kwargs)
        return tuple.__new__(_cls, args)

    def _make(cls, *given, **named):
        # What it is given is checked before the iterable is read.
        if len(given) != 1 or named:
            given = _bound(typename + "._make", 1, ("iterable",), {}, given, named)
        result = tuple.__new__(cls, given[0])
        if len(result) != count:
            raise TypeError("Expected %d arguments, got %d" % (count, len(result)))
        return result

    def _replace(*given, **changes):
        # The tuple is taken by place alone, so that a field may be called
        # `self` and replaced by that name.
        if len(given) != 1:
            given = _bound(typename + "._replace", 0, ("self",), {}, given, {})
        self = given[0]
        result = self._make([changes.pop(f, v) for f, v in zip(fields, self)])
        if changes:
            raise TypeError("Got unexpected field names: %r" % list(changes))
        return result

    def __repr__(self):
        # A tuple another type's `__new__` made of this class may have
        # more or fewer values than the class has fields.
        if len(self) < count:
            raise TypeError("not enough arguments for format string")
        if len(self) > count:
            raise TypeError("not all arguments converted during string formatting")
        shown = ", ".join("%s=%r" % (f, v) for f, v in zip(fields, self))
        return "%s(%s)" % (self.__class__.__name__, shown)

    def _asdict(*given, **named):
        if len(given) != 1 or named:
            given = _bound(typename + "._asdict", 0, ("self",), {}, given, named)
        return dict(zip(fields, given[0]))

    def __getnewargs__(self):
        return tuple(self)

    members = {
        "__new__": __new__,
        "_make": classmethod(_make),
        "_replace": _replace,
        "__replace__": _replace,
        "__repr__": __repr__,
        "_asdict": _asdict,
        "__getnewargs__": __getnewargs__,
        "_fields": fields,
        "_field_defaults": dict(field_defaults),
        "__slots__": (),
        "__match_args__": fields,
        "__doc__": "%s(%s)" % (typename, ", ".join(fields)),
    }
    for at, field in enumerate(fields):
        members[field] = property(_item(at), doc="Alias for field number %d" % at)
    return type(typename, (tuple,), members)


def _item(at):
    return lambda self: self[at]


def _bound(function, taken, names, defaults, given, named):
    """The values of the parameters `names` of `function` that `given`
    gives by place and `named` by name, with `defaults` (by name) for
    those left out: what CPython binds for a function written in Python,
    and what it refuses in its words. A name the function does not have,
    or already given by place, is refused first, then too many values by
    place, then the parameters it lacks. `taken` parameters come before
    `names` and are already given (the class, the tuple)."""
    count = len(names)
    for key in named:
        if key not in names:
            raise TypeError("%s() got an unexpected keyword argument %r" % (function, key))
        if names.index(key) < len(given):
            raise TypeError("%s() got multiple values for argument %r" % (function, key))
    if len(given) > count:
        most = taken + count
        least = most - len(defaults)
        takes = ("%d positional argument%s" % (most, "" if most == 1 else "s")
                 if least == most else "from %d to %d positional arguments" % (least, most))
        raise TypeError("%s() takes %s but %d were given" % (function, takes, taken + len(given)))
    values = list(given)
    missing = []
    for name in names[len(given):]:
        if name in named:
            values.append(named[name])
        elif name in defaults:
            values.append(defaults[name])
        else:
            missing.append(repr(name))
    if missing:
        listed = (" and ".join(missing) if len(missing) < 3
                  else ", ".join(missing[:-1]) + ", and " + missing[-1])
        raise TypeError("%s() missing %d required positional argument%s: %s"
                        % (function, len(missing), "" if len(missing) == 1 else "s", listed))
    return values


class deque:
    def __init__(self, iterable=(), maxlen=None):
        self.maxlen = maxlen
        self._items = []
        for item in iterable:
            self.append(item)

    def append(self, item):
        self._items.append(item)
        if self.maxlen is not None and len(self._items) > self.maxlen:
            self._items.pop(0)

    def appendleft(self, item):
        self._items.insert(0, item)
        if self.maxlen is not None and len(self._items) > self.maxlen:
            self._items.pop()

    def extend(self, iterable):
        # Itself as it was; anything else item by item, so that what an
        # iterable gave before it failed stays.
        if iterable is self:
            iterable = list(iterable)
        for item in iterable:
            self.append(item)

    def extendleft(self, iterable):
        for item in iterable:
            self.appendleft(item)

    def pop(self):
        if not self._items:
            raise IndexError("pop from an empty deque")
        return self._items.pop()

    def popleft(self):
        if not self._items:
            raise IndexError("pop from an empty deque")
        return self._items.pop(0)

    def clear(self):
        self._items = []

    def remove(self, item):
        self._items.remove(item)

    def count(self, item):
        return self._items.count(item)

    def index(self, item, *bounds):
        return self._items.index(item, *bounds)

    def insert(self, at, item):
        self._items.insert(at, item)

    def reverse(self):
        self._items.reverse()

    def rotate(self, n=1):
        if self._items:
            n = n % len(self._items)
            self._items = self._items[-n:] + self._items[:-n]

    def copy(self):
        # An object of a class deriving from deque is made by its class
        # from the deque itself, as CPython makes it: with what iterating
        # it gives.
        if type(self) is deque:
            return deque(self._items, self.maxlen)
        if self.maxlen is None:
            return type(self)(self)
        return type(self)(self, self.maxlen)

    def __len__(self):
        return len(self._items)

    def __iter__(self):
        return iter(list(self._items))

    def __reversed__(self):
        return iter(self._items[::-1])

    def __contains__(self, item):
        return item in self._items

    def __getitem__(self, at):
        return self._items[at]

    def __setitem__(self, at, item):
        self._items[at] = item

    def __delitem__(self, at):
        del self._items[at]

    def __bool__(self):
        return bool(self._items)

    def __eq__(self, other):
        if not isinstance(other, deque):
            return NotImplemented
        # A deque equals itself, and one of another length is not equal,
        # without either being read.
        if self is other:
            return True
        if len(self._items) != len(other._items):
            return False
        return list(self) == list(other)

    def __add__(self, other):
        if not isinstance(other, deque):
            return NotImplemented
        result = self.copy()
        result.extend(other)
        return result

    def __iadd__(self, other):
        self.extend(other)
        return self

    def __mul__(self, n):
        n = _count(n)
        return deque.__imul__(self.copy(), n)

    def __rmul__(self, n):
        n = _count(n)
        return deque.__imul__(self.copy(), n)

    def __imul__(self, n):
        # As CPython repeats one where it is: itself as iterating it gives
        # it, added to it once less than the count, and within a bound only
        # as many times as can change what stays.
        n = _count(n)
        size = len(self._items)
        if size == 0 or n == 1:
            return self
        if n <= 0:
            self.clear()
            return self
        if size == 1:
            if self.maxlen is not None and n > self.maxlen:
                n = self.maxlen
            self._items = self._items * n
            return self
        if self.maxlen is not None and n * size > self.maxlen:
            n = (self.maxlen + size - 1) // size
        items = list(self)
        for _ in range(n - 1):
            self.extend(items)
        return self

    def __repr__(self):
        # A deque that holds itself is written `[...]` where it comes
        # again.
        if any(shown is self for shown in _written):
            return "[...]"
        _written.append(self)
        try:
            name = type(self).__name__
            if self.maxlen is None:
                return "%s(%r)" % (name, list(self))
            return "%s(%r, maxlen=%d)" % (name, list(self), self.maxlen)
        finally:
            _written.pop()


# The deques whose repr is being written, outermost first.
_written = []


def _count(n):
    # How many times a sequence is repeated: the int a number is (the one
    # an object of a class deriving from int keeps, whatever its class
    # makes of `int(n)`), or what `__index__` gives; anything else cannot
    # be one.
    if isinstance(n, int):
        return int.__index__(n)
    index = getattr(type(n), "__index__", None)
    if index is None:
        raise TypeError(
            "can't multiply sequence by non-int of type '%s'" % type(n).__name__)
    return index(n)


class ChainMap:
    def __init__(self, *maps):
        self.maps = list(maps) or [{}]

    def __getitem__(self, key):
        for mapping in self.maps:
            if key in mapping:
                return mapping[key]
        return self.__missing__(key)

    def __missing__(self, key):
        raise KeyError(key)

    def get(self, key, default=None):
        for mapping in self.maps:
            if key in mapping:
                return mapping[key]
        return default

    def __contains__(self, key):
        for mapping in self.maps:
            if key in mapping:
                return True
        return False

    def __setitem__(self, key, value):
        self.maps[0][key] = value

    def __delitem__(self, key):
        del self.maps[0][key]

    def keys(self):
        seen = {}
        for mapping in reversed(self.maps):
            for key in mapping:
                seen[key] = None
        return seen.keys()

    def __iter__(self):
        return iter(self.keys())

    def __len__(self):
        return len(self.keys())

    def items(self):
        return [(key, self[key]) for key in self.keys()]

    def values(self):
        return [self[key] for key in self.keys()]

    def new_child(self, m=None):
        return ChainMap({} if m is None else m, *self.maps)

    @property
    def parents(self):
        return ChainMap(*self.maps[1:])

    def copy(self):
        return ChainMap(dict(self.maps[0]), *self.maps[1:])

    def __bool__(self):
        return any(self.maps)

    def __repr__(self):
        return "ChainMap(%s)" % ", ".join(repr(m) for m in self.maps)


class defaultdict(dict):
    """A dict that makes a missing key's value with default_factory."""

    def __new__(cls, default_factory=None, *args, **kwargs):
        return dict.__new__(cls)

    def __init__(self, default_factory=None, *args, **kwargs):
        if default_factory is not None and not callable(default_factory):
            raise TypeError("first argument must be callable or None")
        self.default_factory = default_factory
        dict.update(self, *args, **kwargs)

    def __getitem__(self, key):
        if key in self:
            return dict.__getitem__(self, key)
        return self.__missing__(key)

    def __missing__(self, key):
        if self.default_factory is None:
            raise KeyError(key)
        value = self.default_factory()
        self[key] = value
        return value

    def copy(self):
        return defaultdict(self.default_factory, dict(self))

    __copy__ = copy

    def __repr__(self):
        return "defaultdict(%r, %r)" % (self.default_factory, dict(self))


class Counter(dict):
    """A dict of counts, a missing key counting zero."""

    def __new__(cls, iterable=None, **kwds):
        return dict.__new__(cls)

    def __init__(self, iterable=None, **kwds):
        self.update(iterable, **kwds)

    def __getitem__(self, key):
        if key in self:
            return dict.__getitem__(self, key)
        return 0

    def update(self, iterable=None, **kwds):
        if iterable is not None:
            if isinstance(iterable, dict):
                for elem, count in iterable.items():
                    self[elem] = self[elem] + count
            else:
                for elem in iterable:
                    self[elem] = self[elem] + 1
        for elem, count in kwds.items():
            self[elem] = self[elem] + count

    def most_common(self, n=None):
        ordered = sorted(self.items(), key=lambda item: item[1], reverse=True)
        return ordered if n is None else ordered[:n]

    def elements(self):
        for elem, count in self.items():
            for _ in range(count):
                yield elem

    def total(self):
        return sum(self.values())

    def subtract(self, iterable=None, **kwds):
        if iterable is not None:
            if isinstance(iterable, dict):
                for elem, count in iterable.items():
                    self[elem] = self[elem] - count
            else:
                for elem in iterable:
                    self[elem] = self[elem] - 1
        for elem, count in kwds.items():
            self[elem] = self[elem] - count

    def __add__(self, other):
        if not isinstance(other, Counter):
            return NotImplemented
        result = Counter()
        for elem, count in self.items():
            newcount = count + other[elem]
            if newcount > 0:
                result[elem] = newcount
        for elem, count in other.items():
            if elem not in self and count > 0:
                result[elem] = count
        return result

    def __sub__(self, other):
        if not isinstance(other, Counter):
            return NotImplemented
        result = Counter()
        for elem, count in self.items():
            newcount = count - other[elem]
            if newcount > 0:
                result[elem] = newcount
        for elem, count in other.items():
            if elem not in self and count < 0:
                result[elem] = 0 - count
        return result

    def __or__(self, other):
        if not isinstance(other, Counter):
            return NotImplemented
        result = Counter()
        for elem, count in self.items():
            other_count = other[elem]
            newcount = other_count if count < other_count else count
            if newcount > 0:
                result[elem] = newcount
        for elem, count in other.items():
            if elem not in self and count > 0:
                result[elem] = count
        return result

    def __and__(self, other):
        if not isinstance(other, Counter):
            return NotImplemented
        result = Counter()
        for elem, count in self.items():
            other_count = other[elem]
            newcount = count if count < other_count else other_count
            if newcount > 0:
                result[elem] = newcount
        return result

    def _keep_positive(self):
        for elem in [elem for elem, count in self.items() if not count > 0]:
            del self[elem]
        return self

    def __iadd__(self, other):
        for elem, count in other.items():
            self[elem] += count
        return self._keep_positive()

    def __isub__(self, other):
        for elem, count in other.items():
            self[elem] -= count
        return self._keep_positive()

    def __ior__(self, other):
        for elem, other_count in other.items():
            if other_count > self[elem]:
                self[elem] = other_count
        return self._keep_positive()

    def __iand__(self, other):
        for elem, count in list(self.items()):
            other_count = other[elem]
            if other_count < count:
                self[elem] = other_count
        return self._keep_positive()

    def __repr__(self):
        if not self:
            return "Counter()"
        return "Counter({%s})" % ", ".join("%r: %r" % item for item in self.most_common())


class UserDict:
    """A dict kept in `data`, for classes that change what a dict does."""

    def __init__(self, dict=None, /, **kwargs):
        self.data = {}
        if dict is not None:
            self.update(dict)
        if kwargs:
            self.update(kwargs)

    def __len__(self):
        return len(self.data)

    def __getitem__(self, key):
        if key in self.data:
            return self.data[key]
        if hasattr(self.__class__, '__missing__'):
            return self.__class__.__missing__(self, key)
        raise KeyError(key)

    def __setitem__(self, key, item):
        self.data[key] = item

    def __delitem__(self, key):
        del self.data[key]

    def __iter__(self):
        return iter(self.data)

    def __contains__(self, key):
        return key in self.data

    def __repr__(self):
        return repr(self.data)

    def __eq__(self, other):
        if isinstance(other, UserDict):
            other = other.data
        return self.data == other

    def __or__(self, other):
        new = self.copy()
        new.update(other)
        return new

    def __ior__(self, other):
        self.update(other)
        return self

    def keys(self):
        return self.data.keys()

    def values(self):
        return self.data.values()

    def items(self):
        return self.data.items()

    def get(self, key, default=None):
        if key in self:
            return self[key]
        return default

    def pop(self, key, *default):
        return self.data.pop(key, *default)

    def popitem(self):
        return self.data.popitem()

    def clear(self):
        self.data.clear()

    def setdefault(self, key, default=None):
        if key not in self:
            self[key] = default
        return self[key]

    def update(self, other=(), /, **kwargs):
        if isinstance(other, UserDict):
            other = other.data
        if hasattr(other, 'keys'):
            for key in other.keys():
                self[key] = other[key]
        else:
            for key, value in other:
                self[key] = value
        for key, value in kwargs.items():
            self[key] = value

    def copy(self):
        new = self.__class__.__new__(self.__class__)
        new.__dict__.update(self.__dict__)
        new.data = dict(self.data)
        return new

    @classmethod
    def fromkeys(cls, iterable, value=None):
        d = cls()
        for key in iterable:
            d[key] = value
        return d


class UserList:
    """A list kept in `data`, for classes that change what a list does."""

    def __init__(self, initlist=None):
        self.data = []
        if initlist is not None:
            if isinstance(initlist, UserList):
                self.data[:] = initlist.data[:]
            else:
                self.data = list(initlist)

    def __repr__(self):
        return repr(self.data)

    def _cast(self, other):
        return other.data if isinstance(other, UserList) else other

    def __lt__(self, other):
        return self.data < self._cast(other)

    def __le__(self, other):
        return self.data <= self._cast(other)

    def __eq__(self, other):
        return self.data == self._cast(other)

    def __gt__(self, other):
        return self.data > self._cast(other)

    def __ge__(self, other):
        return self.data >= self._cast(other)

    def __contains__(self, item):
        return item in self.data

    def __len__(self):
        return len(self.data)

    def __iter__(self):
        return iter(self.data)

    def __getitem__(self, i):
        if isinstance(i, slice):
            return self.__class__(self.data[i])
        return self.data[i]

    def __setitem__(self, i, item):
        self.data[i] = item

    def __delitem__(self, i):
        del self.data[i]

    def __add__(self, other):
        return self.__class__(self.data + list(self._cast(other)))

    def __radd__(self, other):
        return self.__class__(list(self._cast(other)) + self.data)

    def __iadd__(self, other):
        self.data += list(self._cast(other))
        return self

    def __mul__(self, n):
        return self.__class__(self.data * n)

    __rmul__ = __mul__

    def append(self, item):
        self.data.append(item)

    def insert(self, i, item):
        self.data.insert(i, item)

    def pop(self, i=-1):
        return self.data.pop(i)

    def remove(self, item):
        self.data.remove(item)

    def clear(self):
        self.data.clear()

    def copy(self):
        return self.__class__(self)

    def count(self, item):
        return self.data.count(item)

    def index(self, item, *args):
        return self.data.index(item, *args)

    def reverse(self):
        self.data.reverse()

    def sort(self, /, *args, **kwds):
        self.data.sort(*args, **kwds)

    def extend(self, other):
        self.data.extend(self._cast(other))


class UserString:
    """A str kept in `data`, for classes that change what a str does."""

    def __init__(self, seq):
        if isinstance(seq, str):
            self.data = seq
        elif isinstance(seq, UserString):
            self.data = seq.data[:]
        else:
            self.data = str(seq)

    def __str__(self):
        return str(self.data)

    def __repr__(self):
        return repr(self.data)

    def __int__(self):
        return int(self.data)

    def __float__(self):
        return float(self.data)

    def __hash__(self):
        return hash(self.data)

    def _cast(self, other):
        return other.data if isinstance(other, UserString) else other

    def __eq__(self, other):
        return self.data == self._cast(other)

    def __lt__(self, other):
        return self.data < self._cast(other)

    def __le__(self, other):
        return self.data <= self._cast(other)

    def __gt__(self, other):
        return self.data > self._cast(other)

    def __ge__(self, other):
        return self.data >= self._cast(other)

    def __contains__(self, char):
        return self._cast(char) in self.data

    def __len__(self):
        return len(self.data)

    def __iter__(self):
        return iter(self.data)

    def __getitem__(self, index):
        return self.__class__(self.data[index])

    def __add__(self, other):
        return self.__class__(self.data + str(self._cast(other)))

    def __radd__(self, other):
        return self.__class__(str(other) + self.data)

    def __mul__(self, n):
        return self.__class__(self.data * n)

    __rmul__ = __mul__

    def __mod__(self, args):
        return self.__class__(self.data % args)

    def __getattr__(self, name):
        # The methods of str, on the text this holds, giving this class
        # where they give text.
        found = getattr(self.data, name)
        if not callable(found):
            return found
        cls = self.__class__

        def run(*args, **kwargs):
            result = found(*args, **kwargs)
            return cls(result) if isinstance(result, str) else result
        return run


class OrderedDict(dict):
    """A dict that can move its keys to either end, and compares its order."""

    def __new__(cls, *args, **kwargs):
        return dict.__new__(cls)

    def __init__(self, other=(), /, **kwargs):
        dict.update(self, other, **kwargs)

    def move_to_end(self, key, last=True):
        value = dict.pop(self, key)
        if last:
            dict.__setitem__(self, key, value)
        else:
            rest = list(dict.items(self))
            dict.clear(self)
            dict.__setitem__(self, key, value)
            dict.update(self, rest)

    def popitem(self, last=True):
        if not self:
            raise KeyError('dictionary is empty')
        keys = list(dict.keys(self))
        key = keys[-1] if last else keys[0]
        return key, dict.pop(self, key)

    def __repr__(self):
        if not self:
            return f'{type(self).__name__}()'
        return f'{type(self).__name__}({dict(self)!r})'

    def __eq__(self, other):
        if isinstance(other, OrderedDict):
            return list(dict.items(self)) == list(dict.items(other))
        return dict(self) == other

    def __ne__(self, other):
        return not self == other

    def copy(self):
        return type(self)(self)

    __copy__ = copy

    def __or__(self, other):
        new = type(self)(self)
        new.update(other)
        return new

    def __ior__(self, other):
        self.update(other)
        return self
