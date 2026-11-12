"""Python objects to bytes and back, in the pickle format.

Written for uast's Python: it writes protocol 2 opcodes, which every
Python 3 reads, and reads the opcodes of protocols 0 to 5 that hold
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


def _find(module, name):
    __import__(module)
    found = sys.modules[module]
    for part in name.split('.'):
        found = getattr(found, part)
    return found


class Pickler:

    def __init__(self, file, protocol=None, fix_imports=True, buffer_callback=None):
        self._file = file
        self._memo = {}
        self._kept = []

    def reducer_override(self, obj):
        return NotImplemented

    def dump(self, obj):
        self._out = []
        self._out.append(b'\x80\x02')
        self._save(obj)
        self._out.append(b'.')
        self._file.write(b''.join(self._out))

    def clear_memo(self):
        self._memo = {}
        self._kept = []

    def _w(self, data):
        self._out.append(data)

    def _memoize(self, obj):
        index = len(self._memo)
        self._memo[id(obj)] = index
        # The object stays alive, so its id is not reused while pickling.
        self._kept.append(obj)
        if index < 256:
            self._w(b'q' + bytes([index]))
        else:
            self._w(b'r' + struct.pack('<I', index))

    def _get(self, obj):
        index = self._memo.get(id(obj))
        if index is None:
            return False
        if index < 256:
            self._w(b'h' + bytes([index]))
        else:
            self._w(b'j' + struct.pack('<I', index))
        return True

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
        if isinstance(obj, int):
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
        if isinstance(obj, float):
            self._w(b'G' + struct.pack('>d', obj))
            return
        if isinstance(obj, str):
            if self._get(obj):
                return
            data = obj.encode('utf-8', 'surrogatepass')
            self._w(b'X' + struct.pack('<I', len(data)) + data)
            self._memoize(obj)
            return
        if isinstance(obj, bytes):
            # Protocol 2 has no bytes opcode: as Python does, through
            # _codecs.encode of the latin-1 text.
            if self._get(obj):
                return
            if not obj:
                self._global('builtins', 'bytes')
                self._w(b')R')
            else:
                self._global('_codecs', 'encode')
                self._save(obj.decode('latin-1'))
                self._save('latin1')
                self._w(b'\x86R')
            self._memoize(obj)
            return
        if self._get(obj):
            return
        reduced = self.reducer_override(obj)
        if reduced is not NotImplemented:
            self._save_reduce(obj, reduced)
            return
        if isinstance(obj, tuple):
            self._save_tuple(obj)
            return
        if isinstance(obj, list):
            self._w(b']')
            self._memoize(obj)
            self._batch(obj, b'e', b'a')
            return
        if isinstance(obj, dict):
            self._w(b'}')
            self._memoize(obj)
            if obj:
                self._w(b'(')
                for k, v in obj.items():
                    self._save(k)
                    self._save(v)
                self._w(b'u')
            return
        if isinstance(obj, (set, frozenset)):
            name = 'frozenset' if isinstance(obj, frozenset) else 'set'
            self._global('builtins', name)
            self._save(list(obj))
            self._w(b'\x85R')
            self._memoize(obj)
            return
        if isinstance(obj, type) or hasattr(obj, '__qualname__'):
            module, name = _class_path(obj)
            self._global(module, name)
            self._memoize(obj)
            return
        if hasattr(type(obj), '__reduce_ex__'):
            self._save_reduce(obj, obj.__reduce_ex__(2))
            return
        if hasattr(type(obj), '__reduce__'):
            self._save_reduce(obj, obj.__reduce__())
            return
        if isinstance(obj, object) and hasattr(obj, '__dict__'):
            cls = type(obj)
            if hasattr(cls, '__getstate__'):
                state = obj.__getstate__()
            else:
                state = obj.__dict__ or None
            self._save_class(cls)
            self._w(b')\x81')
            self._memoize(obj)
            if state is not None:
                self._save(state)
                self._w(b'b')
            return
        raise PicklingError("can't pickle %r object" % (type(obj).__name__,))

    def _save_class(self, cls):
        if self._get(cls):
            return
        module, name = _class_path(cls)
        self._global(module, name)
        self._memoize(cls)

    def _global(self, module, name):
        self._w(b'c' + module.encode('utf-8') + b'\n' + name.encode('utf-8') + b'\n')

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
        if not items:
            return
        self._w(b'(')
        for item in items:
            self._save(item)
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
            self._w(b'(')
            for item in items:
                self._save(item)
            self._w(b'e')
        if pairs is not None:
            self._w(b'(')
            for k, v in pairs:
                self._save(k)
                self._save(v)
            self._w(b'u')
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


class _Mark:
    pass


_MARK = _Mark()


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
            return __builtins_lookup(name)
        return _find(module, name)

    def load(self):
        data = self._file.read()
        self._data = data
        self._at = 0
        self._stack = []
        self._memo = {}
        while True:
            op = data[self._at]
            self._at += 1
            if op == 0x2e:  # STOP
                self._give_back(len(data) - self._at)
                return self._stack.pop()
            self._op(op)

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

    def _take(self, n):
        out = self._data[self._at:self._at + n]
        self._at += n
        return out

    def _line(self):
        end = self._data.index(b'\n', self._at)
        out = self._data[self._at:end]
        self._at = end + 1
        return out

    def _marked(self):
        stack = self._stack
        k = len(stack) - 1
        while stack[k] is not _MARK:
            k -= 1
        items = stack[k + 1:]
        del stack[k:]
        return items

    def _op(self, op):
        s = self._stack
        if op == 0x80:  # PROTO
            self._take(1)
        elif op == 0x95:  # FRAME
            self._take(8)
        elif op == 0x28:  # MARK
            s.append(_MARK)
        elif op == 0x4e:  # NONE
            s.append(None)
        elif op == 0x88:
            s.append(True)
        elif op == 0x89:
            s.append(False)
        elif op == 0x4b:  # BININT1
            s.append(self._take(1)[0])
        elif op == 0x4d:  # BININT2
            s.append(struct.unpack('<H', self._take(2))[0])
        elif op == 0x4a:  # BININT
            s.append(struct.unpack('<i', self._take(4))[0])
        elif op == 0x8a:  # LONG1
            n = self._take(1)[0]
            s.append(int.from_bytes(self._take(n), 'little', signed=True))
        elif op == 0x8b:  # LONG4
            n = struct.unpack('<i', self._take(4))[0]
            s.append(int.from_bytes(self._take(n), 'little', signed=True))
        elif op == 0x49:  # INT
            line = self._line()
            if line == b'00':
                s.append(False)
            elif line == b'01':
                s.append(True)
            else:
                s.append(int(line))
        elif op == 0x4c:  # LONG
            s.append(int(self._line().rstrip(b'L')))
        elif op == 0x47:  # BINFLOAT
            s.append(struct.unpack('>d', self._take(8))[0])
        elif op == 0x46:  # FLOAT
            s.append(float(self._line()))
        elif op == 0x8c:  # SHORT_BINUNICODE
            n = self._take(1)[0]
            s.append(self._take(n).decode('utf-8', 'surrogatepass'))
        elif op == 0x58:  # BINUNICODE
            n = struct.unpack('<I', self._take(4))[0]
            s.append(self._take(n).decode('utf-8', 'surrogatepass'))
        elif op == 0x8d:  # BINUNICODE8
            n = struct.unpack('<Q', self._take(8))[0]
            s.append(self._take(n).decode('utf-8', 'surrogatepass'))
        elif op == 0x56:  # UNICODE
            s.append(self._line().decode('raw-unicode-escape'))
        elif op == 0x43:  # SHORT_BINBYTES
            n = self._take(1)[0]
            s.append(bytes(self._take(n)))
        elif op == 0x42:  # BINBYTES
            n = struct.unpack('<I', self._take(4))[0]
            s.append(bytes(self._take(n)))
        elif op == 0x8e:  # BINBYTES8
            n = struct.unpack('<Q', self._take(8))[0]
            s.append(bytes(self._take(n)))
        elif op == 0x55:  # SHORT_BINSTRING
            n = self._take(1)[0]
            s.append(self._take(n).decode('latin-1'))
        elif op == 0x54:  # BINSTRING
            n = struct.unpack('<i', self._take(4))[0]
            s.append(self._take(n).decode('latin-1'))
        elif op == 0x29:  # EMPTY_TUPLE
            s.append(())
        elif op == 0x85:
            s[-1:] = [(s[-1],)]
        elif op == 0x86:
            s[-2:] = [(s[-2], s[-1])]
        elif op == 0x87:
            s[-3:] = [(s[-3], s[-2], s[-1])]
        elif op == 0x74:  # TUPLE
            s.append(tuple(self._marked()))
        elif op == 0x5d:  # EMPTY_LIST
            s.append([])
        elif op == 0x6c:  # LIST
            s.append(list(self._marked()))
        elif op == 0x61:  # APPEND
            v = s.pop()
            s[-1].append(v)
        elif op == 0x65:  # APPENDS
            items = self._marked()
            s[-1].extend(items)
        elif op == 0x7d:  # EMPTY_DICT
            s.append({})
        elif op == 0x64:  # DICT
            items = self._marked()
            s.append({items[k]: items[k + 1] for k in range(0, len(items), 2)})
        elif op == 0x73:  # SETITEM
            v = s.pop()
            k = s.pop()
            s[-1][k] = v
        elif op == 0x75:  # SETITEMS
            items = self._marked()
            d = s[-1]
            for k in range(0, len(items), 2):
                d[items[k]] = items[k + 1]
        elif op == 0x8f:  # EMPTY_SET
            s.append(set())
        elif op == 0x90:  # ADDITEMS
            items = self._marked()
            s[-1].update(items)
        elif op == 0x91:  # FROZENSET
            s.append(frozenset(self._marked()))
        elif op == 0x30:  # POP
            if s[-1] is _MARK:
                s.pop()
            else:
                s.pop()
        elif op == 0x31:  # POP_MARK
            self._marked()
        elif op == 0x32:  # DUP
            s.append(s[-1])
        elif op == 0x63:  # GLOBAL
            module = self._line().decode('utf-8')
            name = self._line().decode('utf-8')
            s.append(self.find_class(module, name))
        elif op == 0x93:  # STACK_GLOBAL
            name = s.pop()
            module = s.pop()
            s.append(self.find_class(module, name))
        elif op == 0x52:  # REDUCE
            args = s.pop()
            func = s.pop()
            s.append(func(*args))
        elif op == 0x81:  # NEWOBJ
            args = s.pop()
            cls = s.pop()
            s.append(cls.__new__(cls, *args))
        elif op == 0x92:  # NEWOBJ_EX
            kwargs = s.pop()
            args = s.pop()
            cls = s.pop()
            s.append(cls.__new__(cls, *args, **kwargs))
        elif op == 0x62:  # BUILD
            state = s.pop()
            _build(s[-1], state)
        elif op == 0x70:  # PUT
            self._memo[int(self._line())] = s[-1]
        elif op == 0x71:  # BINPUT
            self._memo[self._take(1)[0]] = s[-1]
        elif op == 0x72:  # LONG_BINPUT
            self._memo[struct.unpack('<I', self._take(4))[0]] = s[-1]
        elif op == 0x94:  # MEMOIZE
            self._memo[len(self._memo)] = s[-1]
        elif op == 0x67:  # GET
            s.append(self._memo[int(self._line())])
        elif op == 0x68:  # BINGET
            s.append(self._memo[self._take(1)[0]])
        elif op == 0x6a:  # LONG_BINGET
            s.append(self._memo[struct.unpack('<I', self._take(4))[0]])
        else:
            raise UnpicklingError('invalid load key, %r.' % (bytes([op]),))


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


def __builtins_lookup(name):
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
