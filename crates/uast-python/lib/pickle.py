"""Python objects to bytes and back, in the pickle format.

Written for uast's Python: it writes protocol 4 opcodes, which Python 3.4
and later read, and reads the opcodes of protocols 0 to 5 that hold
plain data, classes and objects (not out-of-band buffers).
"""

import struct
import sys

HIGHEST_PROTOCOL = 5
DEFAULT_PROTOCOL = 4


class PickleError(Exception):
    pass


class PicklingError(PickleError):
    pass


class UnpicklingError(PickleError):
    pass


def _identity_new(cls, *args):
    return cls.__new__(cls, *args)


def _class_path(obj):
    module = getattr(obj, '__module__', None)
    name = getattr(obj, '__qualname__', None) or obj.__name__
    if module is None:
        raise PicklingError("can't pickle %r: its module is not known" % (obj,))
    return module, name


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


def _find(module, name):
    __import__(module)
    found = sys.modules[module]
    for part in name.split('.'):
        found = getattr(found, part)
    return found


# The builtin types a value of exactly that type is written as itself; an
# object of a class extending one is written as its class and that value.
_PLAIN_TYPES = (str, bytes, int, float, tuple, list, dict, set, frozenset)


class Pickler:

    def __init__(self, file, protocol=None, fix_imports=True, buffer_callback=None):
        self._file = file
        self._memo = {}
        # Strings and bytes are memoized by value, as CPython's interned
        # names are by identity: an attribute name written once is fetched
        # from the memo after that.
        self._values = {}
        self._kept = []

    def reducer_override(self, obj):
        return NotImplemented

    def dump(self, obj):
        self._out = []
        self._out.append(b'\x80\x04')
        self._save(obj)
        self._out.append(b'.')
        self._file.write(b''.join(self._out))
        self._out = None

    def clear_memo(self):
        self._memo = {}
        self._values = {}
        self._kept = []

    def _w(self, data):
        self._out.append(data)

    def _next_index(self):
        return len(self._memo) + len(self._values)

    def _memoize(self, obj):
        self._memo[id(obj)] = self._next_index()
        # The object stays alive, so its id is not reused while pickling.
        self._kept.append(obj)
        self._w(b'\x94')

    def _write_get(self, index):
        if index < 256:
            self._w(b'h' + bytes([index]))
        else:
            self._w(b'j' + struct.pack('<I', index))

    def _get(self, obj):
        index = self._memo.get(id(obj))
        if index is None:
            return False
        self._write_get(index)
        return True

    def _save_str(self, obj):
        index = self._values.get(obj)
        if index is not None:
            self._write_get(index)
            return
        data = obj.encode('utf-8', 'surrogatepass')
        n = len(data)
        if n < 256:
            self._w(b'\x8c' + bytes([n]) + data + b'\x94')
        else:
            self._w(b'X' + struct.pack('<I', n) + data + b'\x94')
        self._values[obj] = self._next_index()

    def _save_bytes(self, obj):
        index = self._values.get(obj)
        if index is not None:
            self._write_get(index)
            return
        n = len(obj)
        if n < 256:
            self._w(b'C' + bytes([n]) + obj + b'\x94')
        else:
            self._w(b'B' + struct.pack('<I', n) + obj + b'\x94')
        self._values[obj] = self._next_index()

    def _save(self, obj):
        if obj is None:
            self._w(b'N')
            return
        if obj is True:
            self._w(b'\x88')
            return
        if obj is False:
            self._w(b'\x89')
            return
        kind = type(obj)
        if kind is str:
            self._save_str(obj)
            return
        if kind is int:
            if 0 <= obj < 256:
                self._w(b'K' + bytes([obj]))
            elif 0 <= obj < 65536:
                self._w(b'M' + struct.pack('<H', obj))
            elif -2147483648 <= obj < 2147483648:
                self._w(b'J' + struct.pack('<i', obj))
            else:
                n = (obj.bit_length() >> 3) + 1
                data = obj.to_bytes(n, 'little', signed=True)
                self._w(b'\x8a' + bytes([n]) + data)
            return
        if kind is float:
            self._w(b'G' + struct.pack('>d', obj))
            return
        if kind is bytes:
            self._save_bytes(obj)
            return
        if self._get(obj):
            return
        reduced = self.reducer_override(obj)
        if reduced is not NotImplemented:
            self._save_reduce(obj, reduced)
            return
        if kind is tuple:
            self._save_tuple(obj)
            return
        if kind is list:
            self._w(b']\x94')
            self._memoize_quietly(obj)
            self._batch(obj, b'e', b'a')
            return
        if kind is dict:
            self._w(b'}\x94')
            self._memoize_quietly(obj)
            self._save_pairs(obj.items())
            return
        if kind is set:
            self._w(b'\x8f\x94')
            self._memoize_quietly(obj)
            if obj:
                self._w(b'(')
                for item in obj:
                    self._save(item)
                self._w(b'\x90')
            return
        if kind is frozenset:
            self._w(b'(')
            for item in obj:
                self._save(item)
            if id(obj) in self._memo:
                self._w(b'1')
                self._get(obj)
                return
            self._w(b'\x91')
            self._memoize(obj)
            return
        if isinstance(obj, type) or hasattr(obj, '__qualname__'):
            module, name = _class_path(obj)
            self._global(module, name)
            self._memoize(obj)
            return
        if hasattr(kind, '__reduce_ex__'):
            self._save_reduce(obj, obj.__reduce_ex__(4))
            return
        if hasattr(kind, '__reduce__'):
            self._save_reduce(obj, obj.__reduce__())
            return
        if isinstance(obj, _PLAIN_TYPES):
            self._save_extending(obj, kind)
            return
        if isinstance(obj, object) and hasattr(obj, '__dict__'):
            self._save_class(kind)
            self._w(b')\x81')
            self._memoize(obj)
            self._save_state(obj)
            return
        raise PicklingError("can't pickle %r object" % (kind.__name__,))

    def _memoize_quietly(self, obj):
        # For an opcode written together with its MEMOIZE.
        self._memo[id(obj)] = self._next_index()
        self._kept.append(obj)

    def _save_state(self, obj, extending=False):
        if hasattr(type(obj), '__getstate__'):
            state = obj.__getstate__()
        else:
            state = getattr(obj, '__dict__', None) or None
            if extending and state and '$value' in state:
                # The value it extends, which its class was given above.
                state = {k: v for k, v in state.items() if k != '$value'} or None
        if state is not None:
            self._save(state)
            self._w(b'b')

    def _save_extending(self, obj, cls):
        # An object of a class extending a builtin type (web_idl's
        # `Identifier(str)`), as CPython's copyreg writes it: made again
        # by the class from the value it extends (or what its own
        # __getnewargs_ex__ or __getnewargs__ gives), then its attributes.
        self._save_class(cls)
        if isinstance(obj, (list, dict)):
            self._w(b')\x81')
            self._memoize(obj)
            if isinstance(obj, list):
                self._batch(iter(obj), b'e', b'a')
            else:
                self._save_pairs(obj.items())
            self._save_state(obj, extending=True)
            return
        if isinstance(obj, (set, frozenset)):
            self._save((list(_wrapped(obj, set)),))
            self._w(b'R')
        else:
            new_args = _own_hook(cls, obj, '__getnewargs_ex__')
            if new_args is not None:
                args, kwargs = new_args
                self._save(tuple(args))
                self._save(dict(kwargs))
                self._w(b'\x92')
            else:
                args = _own_hook(cls, obj, '__getnewargs__')
                if args is None:
                    args = (_wrapped(obj, None),)
                self._save(tuple(args))
                self._w(b'\x81')
        if id(obj) in self._memo:
            # Made while its arguments were written (they lead back to
            # it): this copy goes, the one in the memo stands.
            self._w(b'0')
            self._get(obj)
        else:
            self._memoize(obj)
        self._save_state(obj, extending=True)

    def _save_pairs(self, pairs):
        opened = False
        for k, v in pairs:
            if not opened:
                self._w(b'(')
                opened = True
            self._save(k)
            self._save(v)
        if opened:
            self._w(b'u')

    def _save_class(self, cls):
        if self._get(cls):
            return
        module, name = _class_path(cls)
        self._global(module, name)
        self._memoize(cls)

    def _global(self, module, name):
        self._save_str(module)
        self._save_str(name)
        self._w(b'\x93')

    def _save_tuple(self, obj):
        n = len(obj)
        if n == 0:
            self._w(b')')
            return
        if n > 3:
            self._w(b'(')
        for item in obj:
            self._save(item)
        if id(obj) in self._memo:
            # The tuple held itself: drop what was pushed, use the memo.
            self._w(b'1' if n > 3 else b'0' * n)
            self._get(obj)
            return
        if n <= 3:
            self._w([b'\x85', b'\x86', b'\x87'][n - 1])
        else:
            self._w(b't')
        self._memoize(obj)

    def _batch(self, items, many, one):
        opened = False
        for item in items:
            if not opened:
                self._w(b'(')
                opened = True
            self._save(item)
        if opened:
            self._w(many)

    def _save_reduce(self, obj, reduced):
        if isinstance(reduced, str):
            module = getattr(obj, '__module__', None)
            self._global(module, reduced)
            self._memoize(obj)
            return
        func, args = reduced[0], reduced[1]
        state = reduced[2] if len(reduced) > 2 else None
        items = reduced[3] if len(reduced) > 3 else None
        pairs = reduced[4] if len(reduced) > 4 else None
        setter = reduced[5] if len(reduced) > 5 else None
        if getattr(func, '__name__', None) == '__newobj__':
            self._save_class(args[0])
            self._save(tuple(args[1:]))
            self._w(b'\x81')
        else:
            self._save_callable(func)
            self._save(tuple(args))
            self._w(b'R')
        if obj is not None and id(obj) not in self._memo:
            self._memoize(obj)
        if items is not None:
            self._batch(items, b'e', b'a')
        if pairs is not None:
            self._save_pairs(pairs)
        if state is not None:
            if setter is not None:
                self._save_callable(setter)
                self._save(obj)
                self._save(state)
                self._w(b'\x86R0')
            else:
                self._save(state)
                self._w(b'b')

    def _save_callable(self, func):
        if self._get(func):
            return
        module, name = _class_path(func)
        self._global(module, name)
        self._memoize(func)


class Unpickler:

    def __init__(self, file, fix_imports=True, encoding='ASCII', errors='strict', buffers=None):
        self._file = file

    def find_class(self, module, name):
        if module == 'copy_reg':
            module = 'copyreg'
        if module == '__builtin__':
            module = 'builtins'
        if module == 'copyreg' and name == '_reconstructor':
            return _reconstructor
        if module == '_codecs' and name == 'encode':
            return _codecs_encode
        if module == 'builtins':
            return _builtins_lookup(name)
        return _find(module, name)

    def load(self):
        data = self._file.read()
        if not isinstance(data, bytes):
            data = bytes(data)
        self._data = data
        # What has been read since the last MARK. A MARK sets the stack
        # aside in `_marks` and starts an empty one, so that the opcode
        # which closes the mark takes its items without searching for it.
        self._stack = []
        self._marks = []
        self._memo = {}
        ops = _OPS
        at = 0
        while True:
            op = data[at]
            if op == 0x2e:  # STOP
                self._give_back(len(data) - at - 1)
                return self._stack.pop()
            # One function per opcode, found by the opcode's number. Each
            # is given where its operand starts and returns where the
            # next opcode does.
            at = ops[op](self, at + 1)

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


def _marked(u):
    if not u._marks:
        raise UnpicklingError('could not find MARK')
    items = u._stack
    u._stack = u._marks.pop()
    return items


def _line(u, at):
    data = u._data
    return data[at:data.index(b'\n', at)]


def _op_invalid(u, at):
    raise UnpicklingError('invalid load key, %r.' % (u._data[at - 1:at],))


def _op_proto(u, at):
    return at + 1


def _op_frame(u, at):
    return at + 8


def _op_mark(u, at):
    u._marks.append(u._stack)
    u._stack = []
    return at


def _op_none(u, at):
    u._stack.append(None)
    return at


def _op_true(u, at):
    u._stack.append(True)
    return at


def _op_false(u, at):
    u._stack.append(False)
    return at


def _op_binint1(u, at):
    u._stack.append(u._data[at])
    return at + 1


def _op_binint2(u, at):
    u._stack.append(struct.unpack_from('<H', u._data, at)[0])
    return at + 2


def _op_binint(u, at):
    u._stack.append(struct.unpack_from('<i', u._data, at)[0])
    return at + 4


def _op_long1(u, at):
    data = u._data
    end = at + 1 + data[at]
    u._stack.append(int.from_bytes(data[at + 1:end], 'little', signed=True))
    return end


def _op_long4(u, at):
    data = u._data
    end = at + 4 + struct.unpack_from('<i', data, at)[0]
    u._stack.append(int.from_bytes(data[at + 4:end], 'little', signed=True))
    return end


def _op_int(u, at):
    line = _line(u, at)
    if line == b'00':
        u._stack.append(False)
    elif line == b'01':
        u._stack.append(True)
    else:
        u._stack.append(int(line))
    return at + len(line) + 1


def _op_long(u, at):
    line = _line(u, at)
    u._stack.append(int(line.rstrip(b'L')))
    return at + len(line) + 1


def _op_binfloat(u, at):
    u._stack.append(struct.unpack_from('>d', u._data, at)[0])
    return at + 8


def _op_float(u, at):
    line = _line(u, at)
    u._stack.append(float(line))
    return at + len(line) + 1


def _op_short_binunicode(u, at):
    data = u._data
    end = at + 1 + data[at]
    u._stack.append(data[at + 1:end].decode('utf-8', 'surrogatepass'))
    return end


def _op_binunicode(u, at):
    data = u._data
    end = at + 4 + struct.unpack_from('<I', data, at)[0]
    u._stack.append(data[at + 4:end].decode('utf-8', 'surrogatepass'))
    return end


def _op_binunicode8(u, at):
    data = u._data
    end = at + 8 + struct.unpack_from('<Q', data, at)[0]
    u._stack.append(data[at + 8:end].decode('utf-8', 'surrogatepass'))
    return end


def _op_unicode(u, at):
    line = _line(u, at)
    u._stack.append(line.decode('raw-unicode-escape'))
    return at + len(line) + 1


def _op_short_binbytes(u, at):
    data = u._data
    end = at + 1 + data[at]
    u._stack.append(data[at + 1:end])
    return end


def _op_binbytes(u, at):
    data = u._data
    end = at + 4 + struct.unpack_from('<I', data, at)[0]
    u._stack.append(data[at + 4:end])
    return end


def _op_binbytes8(u, at):
    data = u._data
    end = at + 8 + struct.unpack_from('<Q', data, at)[0]
    u._stack.append(data[at + 8:end])
    return end


def _op_bytearray8(u, at):
    data = u._data
    end = at + 8 + struct.unpack_from('<Q', data, at)[0]
    u._stack.append(bytearray(data[at + 8:end]))
    return end


def _op_short_binstring(u, at):
    data = u._data
    end = at + 1 + data[at]
    u._stack.append(data[at + 1:end].decode('latin-1'))
    return end


def _op_binstring(u, at):
    data = u._data
    end = at + 4 + struct.unpack_from('<i', data, at)[0]
    u._stack.append(data[at + 4:end].decode('latin-1'))
    return end


def _op_empty_tuple(u, at):
    u._stack.append(())
    return at


def _op_tuple1(u, at):
    s = u._stack
    s[-1] = (s[-1],)
    return at


def _op_tuple2(u, at):
    s = u._stack
    s[-2:] = [(s[-2], s[-1])]
    return at


def _op_tuple3(u, at):
    s = u._stack
    s[-3:] = [(s[-3], s[-2], s[-1])]
    return at


def _op_tuple(u, at):
    items = _marked(u)
    u._stack.append(tuple(items))
    return at


def _op_empty_list(u, at):
    u._stack.append([])
    return at


def _op_list(u, at):
    items = _marked(u)
    u._stack.append(items)
    return at


def _op_append(u, at):
    s = u._stack
    v = s.pop()
    s[-1].append(v)
    return at


def _op_appends(u, at):
    items = _marked(u)
    u._stack[-1].extend(items)
    return at


def _op_empty_dict(u, at):
    u._stack.append({})
    return at


def _op_dict(u, at):
    items = _marked(u)
    u._stack.append({items[k]: items[k + 1] for k in range(0, len(items), 2)})
    return at


def _op_setitem(u, at):
    s = u._stack
    v = s.pop()
    k = s.pop()
    s[-1][k] = v
    return at


def _op_setitems(u, at):
    items = _marked(u)
    d = u._stack[-1]
    for k in range(0, len(items), 2):
        d[items[k]] = items[k + 1]
    return at


def _op_empty_set(u, at):
    u._stack.append(set())
    return at


def _op_additems(u, at):
    items = _marked(u)
    u._stack[-1].update(items)
    return at


def _op_frozenset(u, at):
    items = _marked(u)
    u._stack.append(frozenset(items))
    return at


def _op_pop(u, at):
    if u._stack:
        u._stack.pop()
    else:
        _marked(u)
    return at


def _op_pop_mark(u, at):
    _marked(u)
    return at


def _op_dup(u, at):
    s = u._stack
    s.append(s[-1])
    return at


def _op_global(u, at):
    module = _line(u, at)
    at += len(module) + 1
    name = _line(u, at)
    u._stack.append(u.find_class(module.decode('utf-8'), name.decode('utf-8')))
    return at + len(name) + 1


def _op_stack_global(u, at):
    s = u._stack
    name = s.pop()
    module = s.pop()
    s.append(u.find_class(module, name))
    return at


def _op_reduce(u, at):
    s = u._stack
    args = s.pop()
    func = s.pop()
    s.append(func(*args))
    return at


def _op_newobj(u, at):
    s = u._stack
    args = s.pop()
    cls = s.pop()
    s.append(cls.__new__(cls, *args))
    return at


def _op_newobj_ex(u, at):
    s = u._stack
    kwargs = s.pop()
    args = s.pop()
    cls = s.pop()
    s.append(cls.__new__(cls, *args, **kwargs))
    return at


def _op_build(u, at):
    s = u._stack
    state = s.pop()
    _build(s[-1], state)
    return at


def _op_put(u, at):
    line = _line(u, at)
    u._memo[int(line)] = u._stack[-1]
    return at + len(line) + 1


def _op_binput(u, at):
    u._memo[u._data[at]] = u._stack[-1]
    return at + 1


def _op_long_binput(u, at):
    u._memo[struct.unpack_from('<I', u._data, at)[0]] = u._stack[-1]
    return at + 4


def _op_memoize(u, at):
    memo = u._memo
    memo[len(memo)] = u._stack[-1]
    return at


def _op_get(u, at):
    line = _line(u, at)
    u._stack.append(u._memo[int(line)])
    return at + len(line) + 1


def _op_binget(u, at):
    u._stack.append(u._memo[u._data[at]])
    return at + 1


def _op_long_binget(u, at):
    u._stack.append(u._memo[struct.unpack_from('<I', u._data, at)[0]])
    return at + 4


def _by_opcode(known):
    table = [_op_invalid] * 256
    for op, function in known.items():
        table[op] = function
    return table


_OPS = _by_opcode({
    0x80: _op_proto,
    0x95: _op_frame,
    0x28: _op_mark,
    0x4e: _op_none,
    0x88: _op_true,
    0x89: _op_false,
    0x4b: _op_binint1,
    0x4d: _op_binint2,
    0x4a: _op_binint,
    0x8a: _op_long1,
    0x8b: _op_long4,
    0x49: _op_int,
    0x4c: _op_long,
    0x47: _op_binfloat,
    0x46: _op_float,
    0x8c: _op_short_binunicode,
    0x58: _op_binunicode,
    0x8d: _op_binunicode8,
    0x56: _op_unicode,
    0x43: _op_short_binbytes,
    0x42: _op_binbytes,
    0x8e: _op_binbytes8,
    0x96: _op_bytearray8,
    0x55: _op_short_binstring,
    0x54: _op_binstring,
    0x29: _op_empty_tuple,
    0x85: _op_tuple1,
    0x86: _op_tuple2,
    0x87: _op_tuple3,
    0x74: _op_tuple,
    0x5d: _op_empty_list,
    0x6c: _op_list,
    0x61: _op_append,
    0x65: _op_appends,
    0x7d: _op_empty_dict,
    0x64: _op_dict,
    0x73: _op_setitem,
    0x75: _op_setitems,
    0x8f: _op_empty_set,
    0x90: _op_additems,
    0x91: _op_frozenset,
    0x30: _op_pop,
    0x31: _op_pop_mark,
    0x32: _op_dup,
    0x63: _op_global,
    0x93: _op_stack_global,
    0x52: _op_reduce,
    0x81: _op_newobj,
    0x92: _op_newobj_ex,
    0x62: _op_build,
    0x70: _op_put,
    0x71: _op_binput,
    0x72: _op_long_binput,
    0x94: _op_memoize,
    0x67: _op_get,
    0x68: _op_binget,
    0x6a: _op_long_binget,
})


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


def _reconstructor(cls, base, state):
    obj = object.__new__(cls)
    return obj


def _codecs_encode(text, encoding):
    return text.encode(encoding)


def _builtins_lookup(name):
    import builtins
    return getattr(builtins, name)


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
