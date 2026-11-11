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
        for method in cls._methods:
            if not hasattr(instance, method):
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


class MutableSequence(Sequence):
    _methods = ("__getitem__", "__setitem__", "__delitem__", "__len__", "insert")


class ByteString(Sequence):
    _methods = ()


class Set(Collection):
    _methods = ()


class MutableSet(Set):
    _methods = ()


class Mapping(Collection):
    _methods = ()


class MutableMapping(Mapping):
    _methods = ()


class MappingView(Sized):
    _methods = ()


class KeysView(MappingView, Set):
    _methods = ()


class ItemsView(MappingView, Set):
    _methods = ()


class ValuesView(MappingView, Collection):
    _methods = ()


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
