"""Python's collections.abc: the kinds of container, which isinstance
recognizes by the members a value has or the built-in type it is."""

from abc import ABCMeta, abstractmethod


class _Kind(ABCMeta):
    def _abc_check(cls, instance):
        if cls._builtins and isinstance(instance, cls._builtins):
            return True
        # Values of the program's own classes, by the members they have.
        if not cls._methods or not isinstance(type(instance), type):
            return False
        # A member set to None says the value has none (`list.__hash__`).
        for method in cls._methods:
            if getattr(instance, method, None) is None:
                return False
        return True


def _types(*names):
    import builtins
    return tuple(getattr(builtins, name) for name in names)


class _Base(metaclass=_Kind):
    _methods = ()
    _builtins = ()


_iterables = ("str", "bytes", "list", "tuple", "dict", "set", "frozenset", "range")
_sized = ("str", "bytes", "list", "tuple", "dict", "set", "frozenset", "range")


class Hashable(_Base):
    _methods = ("__hash__",)


class Iterable(_Base):
    _methods = ("__iter__",)


class Iterator(Iterable):
    _methods = ("__iter__", "__next__")


class Reversible(Iterable):
    _methods = ("__reversed__", "__iter__")


class Generator(Iterator):
    _methods = ("send", "throw", "__next__")


class Sized(_Base):
    _methods = ("__len__",)


class Container(_Base):
    _methods = ("__contains__",)


class Callable(_Base):
    _methods = ("__call__",)


class Collection(Sized, Iterable, Container):
    _methods = ("__len__", "__iter__", "__contains__")


class Sequence(Reversible, Collection):
    _methods = ("__getitem__", "__len__", "__iter__")

    # The methods a sequence gets from __getitem__ and __len__, as
    # CPython's Sequence mixes them in.
    def __iter__(self):
        i = 0
        try:
            while True:
                v = self[i]
                yield v
                i += 1
        except IndexError:
            return

    def __contains__(self, value):
        for v in self:
            if v is value or v == value:
                return True
        return False

    def __reversed__(self):
        for i in reversed(range(len(self))):
            yield self[i]

    def index(self, value, start=0, stop=None):
        if start is not None and start < 0:
            start = max(len(self) + start, 0)
        if stop is not None and stop < 0:
            stop += len(self)
        i = start
        while stop is None or i < stop:
            try:
                v = self[i]
            except IndexError:
                break
            if v is value or v == value:
                return i
            i += 1
        raise ValueError

    def count(self, value):
        return sum(1 for v in self if v is value or v == value)


class MutableSequence(Sequence):
    _methods = ("__getitem__", "__setitem__", "__delitem__", "__len__", "insert")

    def append(self, value):
        self.insert(len(self), value)

    def clear(self):
        try:
            while True:
                self.pop()
        except IndexError:
            pass

    def reverse(self):
        n = len(self)
        for i in range(n // 2):
            self[i], self[n - i - 1] = self[n - i - 1], self[i]

    def extend(self, values):
        if values is self:
            values = list(values)
        for v in values:
            self.append(v)

    def pop(self, index=-1):
        v = self[index]
        del self[index]
        return v

    def remove(self, value):
        del self[self.index(value)]

    def __iadd__(self, values):
        self.extend(values)
        return self


class ByteString(Sequence):
    _methods = ()


class Set(Collection):
    _methods = ()


class MutableSet(Set):
    _methods = ()


class Mapping(Collection):
    _methods = ()

    # The methods a mapping gets from __getitem__, __iter__ and __len__, as
    # CPython's Mapping mixes them in.
    def get(self, key, default=None):
        try:
            return self[key]
        except KeyError:
            return default

    def __contains__(self, key):
        try:
            self[key]
        except KeyError:
            return False
        else:
            return True

    def keys(self):
        return KeysView(self)

    def items(self):
        return ItemsView(self)

    def values(self):
        return ValuesView(self)

    def __eq__(self, other):
        if not isinstance(other, Mapping):
            return NotImplemented
        return dict(self.items()) == dict(other.items())


class MutableMapping(Mapping):
    _methods = ()

    __marker = object()

    def pop(self, key, default=__marker):
        try:
            value = self[key]
        except KeyError:
            if default is self.__marker:
                raise
            return default
        else:
            del self[key]
            return value

    def popitem(self):
        try:
            key = next(iter(self))
        except StopIteration:
            raise KeyError from None
        value = self[key]
        del self[key]
        return key, value

    def clear(self):
        try:
            while True:
                self.popitem()
        except KeyError:
            pass

    def update(self, other=(), /, **kwds):
        if isinstance(other, Mapping):
            for key in other:
                self[key] = other[key]
        elif hasattr(other, "keys"):
            for key in other.keys():
                self[key] = other[key]
        else:
            for key, value in other:
                self[key] = value
        for key, value in kwds.items():
            self[key] = value

    def setdefault(self, key, default=None):
        try:
            return self[key]
        except KeyError:
            self[key] = default
        return default


class MappingView(Sized):
    _methods = ()

    def __init__(self, mapping):
        self._mapping = mapping

    def __len__(self):
        return len(self._mapping)

    def __repr__(self):
        return f"{type(self).__name__}({self._mapping!r})"


class KeysView(MappingView, Set):
    _methods = ()

    def __contains__(self, key):
        return key in self._mapping

    def __iter__(self):
        yield from self._mapping


class ItemsView(MappingView, Set):
    _methods = ()

    def __contains__(self, item):
        key, value = item
        try:
            v = self._mapping[key]
        except KeyError:
            return False
        return v is value or v == value

    def __iter__(self):
        for key in self._mapping:
            yield (key, self._mapping[key])


class ValuesView(MappingView, Collection):
    _methods = ()

    def __contains__(self, value):
        for key in self._mapping:
            v = self._mapping[key]
            if v is value or v == value:
                return True
        return False

    def __iter__(self):
        for key in self._mapping:
            yield self._mapping[key]


class Awaitable(_Base):
    _methods = ("__await__",)


class Coroutine(Awaitable):
    _methods = ("send", "throw", "close", "__await__")


class AsyncIterable(_Base):
    _methods = ("__aiter__",)


class AsyncIterator(AsyncIterable):
    _methods = ("__aiter__", "__anext__")


class AsyncGenerator(AsyncIterator):
    _methods = ("asend", "athrow")


_builtin = {
    "Hashable": ("str", "bytes", "int", "float", "bool", "tuple", "frozenset"),
    "Iterable": _iterables,
    "Reversible": ("str", "bytes", "list", "tuple", "dict", "range"),
    "Sized": _sized,
    "Container": _sized,
    "Collection": _sized,
    "Sequence": ("str", "bytes", "list", "tuple", "range"),
    "MutableSequence": ("list",),
    "ByteString": ("bytes",),
    "Set": ("set", "frozenset"),
    "MutableSet": ("set",),
    "Mapping": ("dict",),
    "MutableMapping": ("dict",),
    "Callable": (),
}

for _kind in (Hashable, Iterable, Iterator, Reversible, Generator, Sized,
              Container, Callable, Collection, Sequence, MutableSequence,
              ByteString, Set, MutableSet, Mapping, MutableMapping, MappingView,
              KeysView, ItemsView, ValuesView, Awaitable, Coroutine,
              AsyncIterable, AsyncIterator, AsyncGenerator):
    _kind._builtins = _types(*_builtin.get(_kind.__name__, ()))
