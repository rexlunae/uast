"""Shallow and deep copies, after Python's copy."""

import copyreg
from _types import ModuleType as _ModuleType


class Error(Exception):
    pass


error = Error

_atomic = (type(None), bool, int, float, str, bytes, type, frozenset, range)


def _is_atomic(x):
    return isinstance(x, _atomic) or callable(x) and not hasattr(x, "__dict__")


_functions = (type(len), type(_is_atomic))

# The types whose values copy() and deepcopy() give back as they are, the
# value being of exactly that type: CPython's own lists of them. Nothing
# is asked of such a value, not copyreg either. deepcopy() looks into a
# tuple and a frozenset, and into a slice.
_deep_atomic = frozenset((type(None), bool, int, float, str, bytes, type, range) + _functions)
_immutable = _deep_atomic | frozenset((tuple, frozenset, slice))


def _registered(x, cls):
    """What the function registered with copyreg for exactly x's class
    gives for x, None when none is."""
    reductor = copyreg.dispatch_table.get(cls)
    if reductor is None:
        return None
    return reductor(x)


def _refuse_module(x):
    """Refuses an object of a class deriving from ModuleType, which
    `object.__reduce_ex__` cannot reduce, once no hook of its own was
    found. A module itself is its dict here (its `__dict__` and
    `globals()` are the same map), and is copied as one."""
    if type(x) is not dict and isinstance(x, _ModuleType):
        raise TypeError("cannot pickle %r object" % type(x).__name__)


def _new_like(x):
    """An object of x's class with x's attributes, made without __init__."""
    cls = type(x)
    # A `__reduce__` of the class's own is what object's `__reduce_ex__`
    # asks, as CPython's does.
    if hasattr(cls, "__reduce_ex__") or hasattr(cls, "__reduce__"):
        rv = x.__reduce_ex__(4) if hasattr(cls, "__reduce_ex__") else x.__reduce__()
        if isinstance(rv, str):
            return x
        return _reconstruct(x, None, *rv)
    _refuse_module(x)
    y = object.__new__(cls)
    state = x.__getstate__() if hasattr(cls, "__getstate__") else getattr(x, "__dict__", None)
    if state:
        if hasattr(y, "__setstate__"):
            y.__setstate__(state)
        else:
            y.__dict__.update(state)
    return y


def copy(x):
    cls = type(x)
    # A class is itself, whatever its metaclass.
    if cls in _immutable or isinstance(x, type):
        return x
    if cls is list:
        return list(x)
    if cls is dict:
        return dict(x)
    if cls is set:
        return set(x)
    if cls is bytearray:
        return bytearray(x)
    if hasattr(cls, "__copy__"):
        return x.__copy__()
    rv = _registered(x, cls)
    if rv is not None:
        return x if isinstance(rv, str) else _reconstruct(x, None, *rv)
    if isinstance(x, (list, dict)):
        return cls(x)
    if isinstance(x, set):
        return set(x)
    if _is_atomic(x):
        return x
    return _new_like(x)


def deepcopy(x, memo=None, _nil=[]):
    # A memo the caller gave is asked first, about any value.
    d = id(x)
    if memo is None:
        memo = {}
    else:
        y = memo.get(d, _nil)
        if y is not _nil:
            return y
    cls = type(x)
    if cls in _deep_atomic or isinstance(x, type):
        return x
    if hasattr(cls, "__deepcopy__"):
        y = x.__deepcopy__(memo)
    elif cls is list:
        y = []
        memo[d] = y
        for a in x:
            y.append(deepcopy(a, memo))
    elif cls is tuple:
        y = tuple(deepcopy(a, memo) for a in x)
    elif cls is dict:
        y = {}
        memo[d] = y
        for key, value in x.items():
            y[deepcopy(key, memo)] = deepcopy(value, memo)
    elif (rv := _registered(x, cls)) is not None:
        if isinstance(rv, str):
            return x
        y = _reconstruct(x, memo, *rv)
    elif cls is set:
        y = set(deepcopy(a, memo) for a in x)
    elif cls is frozenset:
        y = frozenset(deepcopy(a, memo) for a in x)
    elif cls is bytearray:
        y = bytearray(x)
    elif cls is slice:
        y = slice(deepcopy(x.start, memo), deepcopy(x.stop, memo), deepcopy(x.step, memo))
    elif _is_atomic(x):
        # An object of a class deriving from an immutable builtin type,
        # with nothing registered and no __deepcopy__ of its own, and a
        # frozenset.
        return x
    elif hasattr(cls, "__reduce_ex__") or hasattr(cls, "__reduce__"):
        rv = x.__reduce_ex__(4) if hasattr(cls, "__reduce_ex__") else x.__reduce__()
        if isinstance(rv, str):
            return x
        y = _reconstruct(x, memo, *rv)
    else:
        _refuse_module(x)
        y = object.__new__(cls)
        memo[d] = y
        state = x.__getstate__() if hasattr(cls, "__getstate__") else getattr(x, "__dict__", None)
        if state:
            state = deepcopy(state, memo)
            if hasattr(y, "__setstate__"):
                y.__setstate__(state)
            else:
                y.__dict__.update(state)
    if y is not x:
        memo[d] = y
        # The memo is keyed by identity: what was copied is kept alive
        # as long as the memo is, so that no later value is taken for it.
        try:
            memo[id(memo)].append(x)
        except KeyError:
            memo[id(memo)] = [x]
    return y


def _reconstruct(x, memo, func, args, state=None, listiter=None, dictiter=None):
    deep = memo is not None
    if deep and args:
        args = deepcopy(args, memo)
    y = func(*args)
    if deep:
        memo[id(x)] = y
    if state is not None:
        if deep:
            state = deepcopy(state, memo)
        if hasattr(y, "__setstate__"):
            y.__setstate__(state)
        else:
            if isinstance(state, tuple) and len(state) == 2:
                state, slotstate = state
            else:
                slotstate = None
            if state is not None:
                y.__dict__.update(state)
            if slotstate is not None:
                for key, value in slotstate.items():
                    setattr(y, key, value)
    if listiter is not None:
        for item in listiter:
            y.append(deepcopy(item, memo) if deep else item)
    if dictiter is not None:
        for key, value in dictiter:
            if deep:
                key = deepcopy(key, memo)
                value = deepcopy(value, memo)
            y[key] = value
    return y


# Taken by place only, as `(obj, /, **changes)`: `obj` is a name a
# change may have.
def replace(*given, **changes):
    """Return a new object replacing specified fields with new values.

    This is especially useful for immutable objects, like named tuples or
    frozen dataclasses.
    """
    if not given:
        raise TypeError(
            "replace() missing 1 required positional argument: 'obj'")
    if len(given) > 1:
        raise TypeError("replace() takes 1 positional argument but %d were "
                        "given" % len(given))
    obj = given[0]
    cls = obj.__class__
    func = getattr(cls, '__replace__', None)
    if func is None:
        raise TypeError(f"replace() does not support {cls.__name__} objects")
    return func(obj, **changes)
