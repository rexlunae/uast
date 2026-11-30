"""Python's `types`: the types the native `_types` holds (those of
functions, generators and modules among them), and `SimpleNamespace`,
written here as CPython writes it in C (Objects/namespaceobject.c)."""

from _types import *
from _types import _type_named
from _pickle import own_fields as _own_fields

# The namespaces whose repr is being made, by their ids: one met again
# inside its own repr prints as `namespace(...)`, as CPython's
# Py_ReprEnter makes it.
_in_repr = set()


def _keywords(mapping):
    """Refuses `mapping` when a key of it is no string, as CPython's
    PyArg_ValidateKeywordArguments does."""
    for key in mapping:
        if not isinstance(key, str):
            raise TypeError("keywords must be strings")


class SimpleNamespace:
    """A simple attribute-based namespace."""

    # Taken by place only, as `(mapping_or_iterable=(), /, **kwargs)`:
    # `self` and `mapping_or_iterable` are names a program may give.
    def __init__(*given, **kwargs):
        if not given:
            raise TypeError(
                "descriptor '__init__' of 'types.SimpleNamespace' object "
                "needs an argument")
        self = given[0]
        given = given[1:]
        if len(given) > 1:
            raise TypeError("%s expected at most 1 argument, got %d"
                            % (type(self).__name__, len(given)))
        fields = _own_fields(self)
        if given:
            mapping = given[0]
            if type(mapping) is not dict:
                mapping = dict(mapping)
            _keywords(mapping)
            fields.update(mapping)
        fields.update(kwargs)

    def __repr__(self):
        cls = type(self)
        name = "namespace" if cls is SimpleNamespace else cls.__name__
        key = id(self)
        if key in _in_repr:
            return name + "(...)"
        _in_repr.add(key)
        try:
            fields = _own_fields(self)
            pairs = []
            for field in list(fields):
                if not isinstance(field, str) or not field:
                    continue
                try:
                    value = fields[field]
                except KeyError:
                    continue
                pairs.append("%s=%r" % (field, value))
            return "%s(%s)" % (name, ", ".join(pairs))
        finally:
            _in_repr.discard(key)

    # Two namespaces compare as their attributes do; anything else is not
    # compared with one.
    def __eq__(self, other):
        if isinstance(other, SimpleNamespace):
            return _own_fields(self) == _own_fields(other)
        return NotImplemented

    def __ne__(self, other):
        if isinstance(other, SimpleNamespace):
            return _own_fields(self) != _own_fields(other)
        return NotImplemented

    def __lt__(self, other):
        if isinstance(other, SimpleNamespace):
            return _own_fields(self) < _own_fields(other)
        return NotImplemented

    def __le__(self, other):
        if isinstance(other, SimpleNamespace):
            return _own_fields(self) <= _own_fields(other)
        return NotImplemented

    def __gt__(self, other):
        if isinstance(other, SimpleNamespace):
            return _own_fields(self) > _own_fields(other)
        return NotImplemented

    def __ge__(self, other):
        if isinstance(other, SimpleNamespace):
            return _own_fields(self) >= _own_fields(other)
        return NotImplemented

    __hash__ = None

    def __reduce__(self):
        return (type(self), (), _own_fields(self))

    def __replace__(*given, **changes):
        if not given:
            raise TypeError(
                "descriptor '__replace__' of 'types.SimpleNamespace' object "
                "needs an argument")
        if len(given) > 1:
            raise TypeError("__replace__() takes no positional arguments")
        self = given[0]
        made = type(self)()
        fields = _own_fields(made)
        fields.update(_own_fields(self))
        fields.update(changes)
        return made


_type_named(SimpleNamespace, "types.SimpleNamespace")
