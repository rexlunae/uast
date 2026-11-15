"""How objects of a type are made again, registered by the type, after
Python's copyreg.

Written for uast's Python. `pickle` and `copy` ask `dispatch_table` for a
type's reduction function before the object's own `__reduce_ex__`, and
`pickle` writes and reads the extension codes registered here. The
functions a reduction names (`__newobj__`, `__newobj_ex__`,
`_reconstructor`) live here, where CPython's pickles look for them.
"""

__all__ = ["pickle", "constructor",
           "add_extension", "remove_extension", "clear_extension_cache"]

dispatch_table = {}


def pickle(ob_type, pickle_function, constructor_ob=None):
    """Registers `pickle_function(obj)` as what reduces objects of exactly
    the type `ob_type`."""
    if not callable(pickle_function):
        raise TypeError("reduction functions must be callable")
    dispatch_table[ob_type] = pickle_function
    # Kept for callers that still pass one: it is only checked.
    if constructor_ob is not None:
        constructor(constructor_ob)


def constructor(object):
    if not callable(object):
        raise TypeError("constructors must be callable")


def pickle_complex(c):
    return complex, (c.real, c.imag)


pickle(complex, pickle_complex, complex)

# CPython also registers the type of `int | str` here; this interpreter has
# no union types to register.


def _reconstructor(cls, base, state):
    # What a pickle of protocol 0 or 1 calls for an object of a class of
    # the program: the class, the builtin type it extends, and the value.
    if base is object:
        return object.__new__(cls)
    obj = base.__new__(cls, state)
    if base in (list, dict, set):
        base.__init__(obj, state)
    return obj


def __newobj__(cls, *args):
    return cls.__new__(cls, *args)


def __newobj_ex__(cls, args, kwargs):
    return cls.__new__(cls, *args, **kwargs)


def _slotnames(cls):
    """The names of the slots of `cls` and of its bases, as an object
    holds them (a private `__name` as `_Class__name`), kept on the class
    as `__slotnames__` when it lets it be set."""
    names = cls.__dict__.get("__slotnames__")
    if names is not None:
        return names
    names = []
    if hasattr(cls, "__slots__"):
        for c in cls.__mro__:
            if "__slots__" not in c.__dict__:
                continue
            slots = c.__dict__["__slots__"]
            if isinstance(slots, str):
                slots = (slots,)
            for name in slots:
                if name in ("__dict__", "__weakref__"):
                    continue
                owner = c.__name__.lstrip("_")
                if name.startswith("__") and not name.endswith("__") and owner:
                    name = "_%s%s" % (owner, name)
                names.append(name)
    try:
        cls.__slotnames__ = names
    except Exception:
        pass
    return names


# Extension codes: a number written in place of a global's module and name
# (protocol 2 on), for programs that agree on the numbers. The three maps
# are never rebound, only changed: pickle holds on to them.
_extension_registry = {}  # (module, name) -> code
_inverted_registry = {}  # code -> (module, name)
_extension_cache = {}  # code -> the object it named when last read


def add_extension(module, name, code):
    """Registers `code` for the global `name` of `module`."""
    code = int(code)
    if not 1 <= code <= 0x7fffffff:
        raise ValueError("code out of range")
    key = (module, name)
    if _extension_registry.get(key) == code and _inverted_registry.get(code) == key:
        return
    if key in _extension_registry:
        raise ValueError("key %s is already registered with code %s" %
                         (key, _extension_registry[key]))
    if code in _inverted_registry:
        raise ValueError("code %s is already in use for key %s" %
                         (code, _inverted_registry[code]))
    _extension_registry[key] = code
    _inverted_registry[code] = key


def remove_extension(module, name, code):
    """Takes back a registration made with the same three values."""
    key = (module, name)
    if _extension_registry.get(key) != code or _inverted_registry.get(code) != key:
        raise ValueError("key %s is not registered with code %s" % (key, code))
    del _extension_registry[key]
    del _inverted_registry[code]
    if code in _extension_cache:
        del _extension_cache[code]


def clear_extension_cache():
    _extension_cache.clear()
