"""Python objects to bytes and back, in the pickle format.

Written for uast's Python. The format itself is in Rust (`_pickle`, over
the pickle dialect of the UAST): a value is lowered to the pickle's tree
and written as CPython's pickler writes it, and bytes are read into a tree
and made into values. This module is the Python side: the picklers' API,
their hooks, and how an object no opcode holds is made again
(`_reduction`). Protocols 0 to 5 are read and written, not out-of-band
buffers.
"""

import sys

import _pickle
import copyreg
from copyreg import __newobj__, __newobj_ex__, _reconstructor
from _types import ModuleType as _ModuleType

HIGHEST_PROTOCOL = 5
DEFAULT_PROTOCOL = 4


class PickleError(Exception):
    pass


class PicklingError(PickleError):
    pass


class UnpicklingError(PickleError):
    pass


def _class_path(obj):
    module = getattr(obj, '__module__', None)
    name = getattr(obj, '__qualname__', None) or obj.__name__
    if module is None:
        raise PicklingError("can't pickle %r: its module is not known" % (obj,))
    return module, name


def _module_of(obj):
    """The module the global `obj` is written as is found in. `obj` need
    not have a name of its own: an object whose reduction is a global's
    name is found in its class's module."""
    module = getattr(obj, '__module__', None)
    if module is None:
        if _is_builtin(obj):
            return 'builtins'
        raise PicklingError("can't pickle %r: its module is not known" % (obj,))
    return module


def _is_builtin(obj):
    """Whether `obj` is a builtin function or type, named in `builtins`."""
    import builtins
    name = getattr(obj, '__name__', None)
    return isinstance(name, str) and getattr(builtins, name, None) is obj


def _bound_type(obj):
    """The type a builtin method such as `object.__new__` is bound to: as
    CPython's pickler makes such a method again, `getattr(type, name)`."""
    if type(obj) is not type(len):
        return None
    owner = getattr(obj, '__self__', None)
    return owner if isinstance(owner, type) else None


def _wrapped(obj, base):
    """The builtin value `obj` extends, as it is held, not as the class's
    own conversions (`__str__`, `__iter__`) would give it."""
    fields = getattr(obj, '__dict__', None)
    if fields is not None and '$value' in fields:
        return fields['$value']
    for kind in (base,) if base is not None else (str, bytes, int, float, tuple):
        if isinstance(obj, kind):
            return kind(obj)
    return obj


def _own_hook(cls, obj, name):
    """What `obj`'s `name` hook gives, when a class of the program defines
    one (not the builtin type it extends)."""
    hook = getattr(cls, name, None)
    if hook is None:
        return None
    for base in (str, bytes, int, float, tuple, frozenset, set):
        if isinstance(obj, base) and hook is getattr(base, name, None):
            return None
    # Read through the object, so that a static or class method binds as
    # it should.
    return getattr(obj, name)()


def _same_global(obj, module, name):
    """Refuses `obj` as the global `name` of `module` unless that is what
    loading it would find, as CPython's pickler does."""
    try:
        __import__(module)
    except ImportError:
        raise PicklingError("Can't pickle %r: import of module %r failed"
                            % (obj, module)) from None
    try:
        found = _find(module, name)
    except (ImportError, KeyError, AttributeError):
        raise PicklingError("Can't pickle %r: attribute lookup %s on %s failed"
                            % (obj, name, module)) from None
    if found is not obj:
        raise PicklingError("Can't pickle %r: it's not the same object as %s.%s"
                            % (obj, module, name))


def _find(module, name):
    __import__(module)
    found = sys.modules[module]
    for part in name.split('.'):
        found = getattr(found, part)
    return found


# The builtin types a value of exactly that type is written as itself; an
# object of a class extending one is written as its class and that value.
_PLAIN_TYPES = (str, bytes, int, float, tuple, list, dict, set, frozenset)


def _state(obj, extending=False):
    if hasattr(type(obj), '__getstate__'):
        return obj.__getstate__()
    state = getattr(obj, '__dict__', None) or None
    if extending and state and '$value' in state:
        # The value it extends, which its class is given when it is made.
        state = {k: v for k, v in state.items() if k != '$value'} or None
    return state


def _batch(it):
    """The next items of the iterator `it`, at most a batch of them (1000),
    taken as CPython's pickler takes them: each batch is saved before the
    next is taken."""
    items = []
    while len(items) < 1000:
        try:
            items.append(next(it))
        except StopIteration:
            break
    return items


def _reduction(obj, proto):
    """How `obj`, a value no opcode holds, is made again, in the form
    `__reduce_ex__` gives: a global's name, or `(callable, args, state,
    items, pairs, setter)`. `_pickle` writes what it says."""
    kind = type(obj)
    if _is_builtin(obj):
        return obj.__name__
    owner = _bound_type(obj)
    if owner is not None:
        return (getattr, (owner, obj.__name__))
    if isinstance(obj, type) or hasattr(obj, '__qualname__'):
        module, name = _class_path(obj)
        _same_global(obj, module, name)
        return name
    if hasattr(kind, '__reduce_ex__'):
        return obj.__reduce_ex__(proto)
    if hasattr(kind, '__reduce__'):
        return obj.__reduce__()
    # A module, which CPython's `object.__reduce_ex__` refuses. Before
    # protocol 2 copyreg refuses a module itself, and tries to make a
    # module of an object of a class deriving from ModuleType.
    if isinstance(obj, _ModuleType):
        if proto < 2 and kind is not _ModuleType:
            raise TypeError("module() argument 'name' must be str, not %s"
                            % kind.__name__)
        raise TypeError("cannot pickle %r object" % kind.__name__)
    if proto < 2 and (isinstance(obj, _PLAIN_TYPES) or hasattr(obj, '__dict__')):
        return _reduce_before_2(obj, kind)
    if isinstance(obj, _PLAIN_TYPES):
        return _extending(obj, kind)
    if isinstance(obj, object) and hasattr(obj, '__dict__'):
        return (__newobj__, (kind,), _state(obj))
    raise PicklingError("can't pickle %r object" % (kind.__name__,))


def _extending(obj, cls):
    # An object of a class extending a builtin type (web_idl's
    # `Identifier(str)`), as CPython's copyreg reduces it: made again by
    # the class from the value it extends (or what its own
    # __getnewargs_ex__ or __getnewargs__ gives), then its items and its
    # attributes.
    state = _state(obj, extending=True)
    if isinstance(obj, list):
        return (__newobj__, (cls,), state, iter(obj))
    if isinstance(obj, dict):
        return (__newobj__, (cls,), state, None, iter(obj.items()))
    if isinstance(obj, (set, frozenset)):
        return (cls, (list(_wrapped(obj, set)),), state)
    new_args = _own_hook(cls, obj, '__getnewargs_ex__')
    if new_args is not None:
        args, kwargs = new_args
        return (__newobj_ex__, (cls, tuple(args), dict(kwargs)), state)
    args = _own_hook(cls, obj, '__getnewargs__')
    if args is None:
        args = (_wrapped(obj, None),)
    return (__newobj__, (cls,) + tuple(args), state)


def _reduce_before_2(obj, cls):
    # Protocols 0 and 1 have no NEWOBJ: as copyreg._reduce_ex gives it,
    # `copyreg._reconstructor(cls, base, value)` with the builtin type the
    # class extends and the value it holds, then its attributes.
    base = object
    for kind in _PLAIN_TYPES:
        if isinstance(obj, kind):
            base = kind
            break
    value = None if base is object else base(_wrapped(obj, base))
    state = _state(obj, extending=base is not object)
    if state is None:
        return (_reconstructor, (cls, base, value))
    return (_reconstructor, (cls, base, value), state)


def _own(obj, name, base):
    """`obj`'s method `name`, when it has one of its own and not `base`'s."""
    fields = getattr(obj, '__dict__', None)
    if fields and name in fields:
        return fields[name]
    method = getattr(type(obj), name, None)
    if method is None or method is getattr(base, name, None):
        return None
    return getattr(obj, name)


class Pickler:

    def __init__(self, file, protocol=None, fix_imports=True, buffer_callback=None):
        if protocol is None:
            protocol = DEFAULT_PROTOCOL
        elif protocol < 0:
            protocol = HIGHEST_PROTOCOL
        elif protocol > HIGHEST_PROTOCOL:
            raise ValueError("pickle protocol must be <= %d" % HIGHEST_PROTOCOL)
        self._file = file
        # As CPython's unpickler has it before a load: protocol 0, whose
        # Python 2 names find_class maps.
        self.proto = 0
        self.proto = protocol
        self.bin = protocol >= 1
        self.fast = 0

    def reducer_override(self, obj):
        return NotImplemented

    def dump(self, obj):
        # The pickler's own table of reduction functions, when it has
        # one, and otherwise copyreg's.
        table = getattr(self, 'dispatch_table', copyreg.dispatch_table)
        data = _pickle.dumps(
            obj,
            self.proto,
            _own(self, 'persistent_id', Pickler),
            _own(self, 'reducer_override', Pickler),
            table,
            _extension_code if copyreg._extension_registry else None,
        )
        self._file.write(data)

    def clear_memo(self):
        # Each dump has its own memo: nothing is kept between them.
        pass


class Unpickler:

    def __init__(self, file, fix_imports=True, encoding='ASCII', errors='strict', buffers=None):
        self._file = file
        # As CPython's unpickler has it before a load: protocol 0, whose
        # Python 2 names find_class maps.
        self.proto = 0

    def find_class(self, module, name):
        # A Python 2 name, as a pickle of protocol 0 to 2 has it (CPython's
        # fix_imports); a later protocol's names are Python 3's already.
        if self.proto < 3:
            module, name = _pickle.python3_global(module, name)
        if module == '_codecs' and name == 'encode':
            return _codecs_encode
        if module == 'builtins':
            return _builtins_lookup(name)
        return _find(module, name)

    def load(self):
        data = self._file.read()
        if not isinstance(data, bytes):
            data = bytes(data)
        # An unpickler with its own find_class sees each global as written,
        # even one that only spells a set or bytes for an older protocol.
        own_find_class = type(self).find_class is not Unpickler.find_class
        # The protocol the pickle names, as CPython's unpickler has it when
        # find_class is called (0 for one that names none).
        self.proto = data[1] if data[:1] == b'\x80' and len(data) > 1 else 0
        value, end = _pickle.loads(data, self.find_class,
                                   getattr(self, 'persistent_load', None), own_find_class)
        self._give_back(len(data) - end)
        return value

    def _give_back(self, unread):
        # A file holding more after the pickle is left just past it, as
        # CPython's unpickler leaves it, for whatever reads on; a stream
        # that cannot seek keeps its place past it.
        if not unread:
            return
        try:
            if not self._file.seekable():
                return
        except AttributeError:
            if not (hasattr(self._file, "seek") and hasattr(self._file, "tell")):
                return
        except (OSError, ValueError):
            return
        try:
            self._file.seek(self._file.tell() - unread)
        except (OSError, ValueError):
            pass



def _build(obj, state):
    setstate = getattr(obj, '__setstate__', None)
    if setstate is not None:
        setstate(state)
        return
    slots = None
    if isinstance(state, tuple) and len(state) == 2:
        state, slots = state
    if state:
        obj.__dict__.update(state)
    if slots:
        for k, v in slots.items():
            setattr(obj, k, v)


def _instantiate(cls, args):
    # INST and OBJ, of protocols 0 and 1, as CPython makes them.
    if args or not isinstance(cls, type) or hasattr(cls, '__getinitargs__'):
        return cls(*args)
    return cls.__new__(cls)


def _registered(table, kind):
    """What a pickler's own `dispatch_table`, any mapping, holds for the
    type `kind`: it is indexed, as CPython's pickler does, and a KeyError
    says nothing is registered."""
    try:
        return table[kind]
    except KeyError:
        return None


def _extension_code(module, name):
    """The extension code registered for a global, None when it has none."""
    return copyreg._extension_registry.get((module, name))


def _extension(code, find_class):
    """The global an extension code stands for, found by the unpickler's
    `find_class` the first time and kept by copyreg after."""
    obj = copyreg._extension_cache.get(code)
    if obj is not None:
        return obj
    key = copyreg._inverted_registry.get(code)
    if not key:
        if code <= 0:
            raise UnpicklingError('EXT specifies code <= 0')
        raise ValueError('unregistered extension code %d' % code)
    obj = find_class(*key)
    copyreg._extension_cache[code] = obj
    return obj


def _codecs_encode(text, encoding):
    return text.encode(encoding)


def _builtins_lookup(name):
    # A nested name (`int.from_bytes`) is looked up a part at a time.
    import builtins
    found = builtins
    for part in name.split('.'):
        found = getattr(found, part)
    return found


def dump(obj, file, protocol=None, *, fix_imports=True, buffer_callback=None):
    Pickler(file, protocol).dump(obj)


class _Bytes:

    def __init__(self, data=b''):
        self.parts = []
        self.data = data

    def write(self, data):
        self.parts.append(data)

    def read(self):
        return self.data


def dumps(obj, protocol=None, *, fix_imports=True, buffer_callback=None):
    out = _Bytes()
    Pickler(out, protocol).dump(obj)
    return b''.join(out.parts)


def load(file, *, fix_imports=True, encoding='ASCII', errors='strict', buffers=None):
    return Unpickler(file).load()


def loads(data, *, fix_imports=True, encoding='ASCII', errors='strict', buffers=None):
    return Unpickler(_Bytes(data)).load()
