"""Shallow and deep copies, after Python's copy."""

import copyreg


class Error(Exception):
    pass


error = Error

_atomic = (type(None), bool, int, float, str, bytes, type, frozenset, range)


def _is_atomic(x):
    return isinstance(x, _atomic) or callable(x) and not hasattr(x, "__dict__")


def _registered(x, cls):
    """What the function registered with copyreg for exactly x's class
    gives for x, None when there is none. A builtin type itself is copied
    as that type is, whatever is registered for it."""
    if cls in _atomic or cls in (list, tuple, dict, set, bytearray):
        return None
    reductor = copyreg.dispatch_table.get(cls)
    if reductor is None:
        return None
    return reductor(x)


def _new_like(x):
    """An object of x's class with x's attributes, made without __init__."""
    cls = type(x)
    if hasattr(cls, "__reduce_ex__"):
        rv = x.__reduce_ex__(4)
        if isinstance(rv, str):
            return x
        return _reconstruct(x, None, *rv)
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
    if hasattr(cls, "__copy__"):
        return x.__copy__()
    rv = _registered(x, cls)
    if rv is not None:
        return x if isinstance(rv, str) else _reconstruct(x, None, *rv)
    if isinstance(x, list):
        return cls(x) if cls is not list else list(x)
    if isinstance(x, dict):
        return cls(x) if cls is not dict else dict(x)
    if isinstance(x, set):
        return set(x)
    if isinstance(x, tuple) and cls is tuple:
        return x
    if _is_atomic(x):
        return x
    return _new_like(x)


def deepcopy(x, memo=None, _nil=[]):
    if memo is None:
        memo = {}
    d = id(x)
    y = memo.get(d, _nil)
    if y is not _nil:
        return y
    cls = type(x)
    if _is_atomic(x):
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
    elif cls is set:
        y = set(deepcopy(a, memo) for a in x)
    elif (rv := _registered(x, cls)) is not None:
        if isinstance(rv, str):
            return x
        y = _reconstruct(x, memo, *rv)
    elif hasattr(cls, "__reduce_ex__"):
        rv = x.__reduce_ex__(4)
        if isinstance(rv, str):
            return x
        y = _reconstruct(x, memo, *rv)
    else:
        y = object.__new__(cls)
        memo[d] = y
        state = x.__getstate__() if hasattr(cls, "__getstate__") else getattr(x, "__dict__", None)
        if state:
            state = deepcopy(state, memo)
            if hasattr(y, "__setstate__"):
                y.__setstate__(state)
            else:
                y.__dict__.update(state)
    memo[d] = y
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
