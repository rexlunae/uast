"""C ABI values and calls, executed by UAST's native libffi bridge.

Only the default C calling convention is supported. Unions, bit fields,
packing overrides and asynchronous callbacks are refused explicitly.
"""
import _native_ffi as _ffi
import struct as _struct


def _align(n, a):
    return (n + a - 1) // a * a


class _CTypeMeta(type):
    def __mul__(cls, length):
        if not isinstance(length, int) or length < 0:
            raise ValueError('array length must be a nonnegative integer')
        key = (cls, length)
        if key not in _arrays:
            _arrays[key] = _CTypeMeta(cls.__name__ + '_Array_' + str(length),
                                    (Array,), {'_type_': cls, '_length_': length})
        return _arrays[key]

    def __rmul__(cls, length):
        return cls * length

    def __getattr__(cls, name):
        _prepare(cls)
        if name in cls.__dict__:
            return cls.__dict__[name]
        raise AttributeError(name)


_arrays = {}
_pointers = {}
_callbacks = {}


def _spec(cls):
    if cls is None:
        return 'void'
    kind = cls._kind_
    if kind == 'array':
        return tuple(_spec(cls._type_) for _ in range(cls._length_))
    if kind == 'struct':
        _prepare(cls)
        return tuple(_spec(t) for _, t in cls._all_fields_)
    return cls._abi_


def sizeof(value):
    cls = value if isinstance(value, type) else type(value)
    if cls._kind_ == 'array':
        return sizeof(cls._type_) * cls._length_
    if cls._kind_ == 'struct':
        _prepare(cls)
        return cls._size_
    return _ffi.layout(_spec(cls))[0]


def alignment(value):
    cls = value if isinstance(value, type) else type(value)
    if cls._kind_ == 'array':
        return alignment(cls._type_)
    if cls._kind_ == 'struct':
        _prepare(cls)
        return cls._align_
    return _ffi.layout(_spec(cls))[1]


class _Field:
    def __init__(self, typ, offset):
        self.type = typ
        self.offset = offset
        self.size = sizeof(typ)

    def __get__(self, obj, owner):
        if obj is None:
            return self
        return _from_raw(self.type, _view(obj._mem, self.offset, self.size), obj)

    def __set__(self, obj, value):
        _store(self.type, obj._mem, value, offset=self.offset, keeper=_data_keeper(obj))


def _prepare(cls):
    if cls._kind_ != 'struct' or '_all_fields_' in cls.__dict__:
        return
    if cls.__dict__.get('_pack_', 0) or cls.__dict__.get('_align_', 0):
        raise NotImplementedError('ctypes packing and alignment overrides are not supported')
    fields = []
    for base in cls.__bases__:
        if getattr(base, '_kind_', None) == 'struct':
            _prepare(base)
            fields.extend(base._all_fields_)
    fields.extend(cls.__dict__.get('_fields_', []))
    offset = 0
    align = 1
    for field in fields:
        if len(field) != 2:
            raise NotImplementedError('ctypes bit fields are not supported')
        name, typ = field
        a = alignment(typ)
        align = max(align, a)
        offset = _align(offset, a)
        setattr(cls, name, _Field(typ, offset))
        offset += sizeof(typ)
    cls._all_fields_ = fields
    cls._size_ = _align(offset, align)
    cls._align_ = align


def _view(memory, offset, size):
    # First validate the range; view() itself also serves explicit
    # from_address(), whose address is supplied by the program.
    _ffi.read(memory, offset, size)
    return _ffi.view(_ffi.address(memory) + offset, size, memory)


class _CData(metaclass=_CTypeMeta):
    _kind_ = 'abstract'

    @property
    def _b_base_(self):
        return getattr(self, '_base_object', None)

    @property
    def _b_needsfree_(self):
        return int(_ffi.owns_storage(self._mem))

    @classmethod
    def _from_memory(cls, memory, base=None):
        obj = object.__new__(cls)
        obj._mem = memory
        obj._base_object = base
        _ffi.register_finalizer(obj)
        return obj

    @classmethod
    def from_address(cls, address):
        return cls._from_memory(_ffi.view(address, sizeof(cls), None))

    @classmethod
    def from_buffer_copy(cls, source):
        if len(source) < sizeof(cls):
            raise ValueError('buffer too small')
        obj = cls()
        _ffi.write(obj._mem, 0, source[:sizeof(cls)])
        return obj


class _SimpleCData(_CData):
    _kind_ = 'scalar'
    _value_kind_ = 'number'

    def __init__(self, value=0):
        self._mem = _ffi.allocate(sizeof(type(self)))
        _SimpleCData.value.fset(self, value)

    @property
    def value(self):
        data = _ffi.read(self._mem, 0, sizeof(type(self)))
        value = _struct.unpack('@' + self._format_, data)[0]
        if self._value_kind_ == 'string':
            return _ffi.string(value)
        if self._value_kind_ == 'object':
            return _ffi.object(value)
        if self._abi_ == 'pointer':
            return value or None
        return value

    @value.setter
    def value(self, value):
        kind = self._value_kind_
        if self._format_ == 'c':
            if isinstance(value, int) and 0 <= value <= 255:
                value = bytes([value])
            _ffi.write(self._mem, 0, _struct.pack('@c', value))
            return
        if self._format_ == '?':
            value = bool(value)
        if kind == 'object':
            value, owner = _ffi.object_address(value)
            _ffi.keep(self._mem, owner)
        elif kind == 'string' and isinstance(value, bytes):
            data = _ffi.allocate(len(value) + 1)
            _ffi.write(data, 0, value + b'\0')
            value = _ffi.address(data)
            _ffi.keep(self._mem, data)
        elif self._abi_ == 'pointer':
            if value is None:
                value = 0
            if not isinstance(value, int):
                raise TypeError('integer address expected')
        if self._abi_[0] in ('i', 'u') or self._abi_ == 'pointer':
            if not isinstance(value, int):
                raise TypeError('integer expected')
            bits = sizeof(type(self)) * 8
            value %= 2 ** bits
            if self._abi_[0] == 'i' and value >= 2 ** (bits - 1):
                value -= 2 ** bits
        _ffi.write(self._mem, 0, _struct.pack('@' + self._format_, value))

    def __bool__(self):
        return bool(self.value)

    @classmethod
    def from_param(cls, value):
        if isinstance(value, cls):
            return value
        return cls(value)


def _scalar(name, abi, fmt):
    return _CTypeMeta(name, (_SimpleCData,), {'_abi_': abi, '_format_': fmt,
                                            '_direct_': True})


c_byte = _scalar('c_byte', 'i8', 'b')
c_ubyte = _scalar('c_ubyte', 'u8', 'B')
c_short = _scalar('c_short', 'i16', 'h')
c_ushort = _scalar('c_ushort', 'u16', 'H')
c_int = _scalar('c_int', 'i32', 'i')
c_uint = _scalar('c_uint', 'u32', 'I')
c_long = _scalar('c_long', 'i' + str(_ffi.long_size * 8), 'l')
c_ulong = _scalar('c_ulong', 'u' + str(_ffi.long_size * 8), 'L')
c_longlong = _scalar('c_longlong', 'i64', 'q')
c_ulonglong = _scalar('c_ulonglong', 'u64', 'Q')
c_float = _scalar('c_float', 'f32', 'f')
c_double = _scalar('c_double', 'f64', 'd')
c_bool = _scalar('c_bool', 'u8', '?')
c_char = _scalar('c_char', 'u8', 'c')
c_size_t = c_ulong if _ffi.pointer_size == _ffi.long_size else c_ulonglong
c_ssize_t = c_long if _ffi.pointer_size == _ffi.long_size else c_longlong
c_int8 = c_byte
c_uint8 = c_ubyte
c_int16 = c_short
c_uint16 = c_ushort
c_int32 = c_int
c_uint32 = c_uint
c_int64 = c_longlong
c_uint64 = c_ulonglong


class c_void_p(_SimpleCData):
    _abi_ = 'pointer'
    _format_ = 'P'
    _direct_ = True
    _value_kind_ = 'address'

    def __init__(self, value=None):
        _SimpleCData.__init__(self, value)


class c_char_p(_SimpleCData):
    _abi_ = 'pointer'
    _format_ = 'P'
    _direct_ = True
    _value_kind_ = 'string'

    def __init__(self, value=None):
        _SimpleCData.__init__(self, value)


class py_object(_SimpleCData):
    _abi_ = 'pointer'
    _format_ = 'P'
    _direct_ = True
    _value_kind_ = 'object'

    def __init__(self, value=None):
        _SimpleCData.__init__(self, value)


def _address_value(value):
    return _struct.unpack('@P', _ffi.read(value._mem, 0, _ffi.pointer_size))[0]

def _set_address(value, address):
    _ffi.write(value._mem, 0, _struct.pack('@P', address or 0))


class Structure(_CData):
    _kind_ = 'struct'

    def __new__(cls, *args, **kwargs):
        _prepare(cls)
        obj = object.__new__(cls)
        obj._mem = _ffi.allocate(sizeof(cls))
        return obj

    def __init__(self, *values, **kwargs):
        fields = type(self)._all_fields_
        if len(values) > len(fields):
            raise TypeError('too many initializers')
        for n, value in enumerate(values):
            setattr(self, fields[n][0], value)
        for name, value in kwargs.items():
            setattr(self, name, value)


class Union:
    def __init__(self, *args, **kwargs):
        raise NotImplementedError('ctypes unions are not supported')


class Array(_CData):
    _kind_ = 'array'

    def __init__(self, *values):
        self._mem = _ffi.allocate(sizeof(type(self)))
        if len(values) > len(self):
            raise IndexError('invalid index')
        for n, value in enumerate(values):
            self[n] = value

    def __len__(self):
        return self._length_

    def __getitem__(self, index):
        if isinstance(index, slice):
            return [self[n] for n in range(*index.indices(len(self)))]
        if index < 0:
            index += len(self)
        if index < 0 or index >= len(self):
            raise IndexError('invalid index')
        size = sizeof(self._type_)
        return _from_raw(self._type_, _view(self._mem, index * size, size), self)

    def __setitem__(self, index, value):
        if index < 0:
            index += len(self)
        if index < 0 or index >= len(self):
            raise IndexError('invalid index')
        size = sizeof(self._type_)
        _store(self._type_, self._mem, value, offset=index * size, keeper=_data_keeper(self))


class _Pointer(_CData):
    _kind_ = 'pointer'
    _abi_ = 'pointer'
    _format_ = 'P'
    _value_kind_ = 'address'
    _direct_ = False

    def __init__(self, value=None):
        self._mem = _ffi.allocate(_ffi.pointer_size)
        if value is not None:
            if not isinstance(value, self._type_):
                raise TypeError('incompatible pointer initializer')
            _set_address(self, addressof(value))
            _ffi.keep(self._mem, value)

    def __bool__(self):
        return bool(_address_value(self))

    @property
    def contents(self):
        if not _address_value(self):
            raise ValueError('NULL pointer access')
        return self._type_._from_memory(_ffi.view(_address_value(self), sizeof(self._type_), self), self)

    @contents.setter
    def contents(self, value):
        if not isinstance(value, self._type_):
            raise TypeError('incompatible pointer contents')
        _set_address(self, addressof(value))
        _ffi.keep(self._mem, value)

    def __getitem__(self, index):
        if not _address_value(self):
            raise ValueError('NULL pointer access')
        size = sizeof(self._type_)
        return _from_raw(self._type_, _ffi.view(_address_value(self) + index * size, size, self), self)

    def __setitem__(self, index, value):
        if not _address_value(self):
            raise ValueError('NULL pointer access')
        size = sizeof(self._type_)
        target = _ffi.view(_address_value(self) + index * size, size, self)
        _store(self._type_, target, value, keeper=_data_keeper(self))


def POINTER(cls):
    if cls is None:
        return c_void_p
    if cls not in _pointers:
        _pointers[cls] = _CTypeMeta('LP_' + cls.__name__, (_Pointer,), {'_type_': cls})
    return _pointers[cls]


def pointer(value):
    return POINTER(type(value))(value)


def addressof(value):
    return _ffi.address(value._mem)


def byref(value, offset=0):
    result = c_void_p(addressof(value) + offset)
    _ffi.keep(result._mem, value)
    return result


def cast(value, typ):
    if typ._abi_ != 'pointer':
        raise TypeError('cast target must be a pointer type')
    result = typ()
    if isinstance(value, Array):
        address = addressof(value)
    elif value is None:
        address = 0
    else:
        address = value if isinstance(value, int) else _address_value(value)
    _set_address(result, address)
    if value is not None and not isinstance(value, int):
        _ffi.keep(result._mem, value)
    return result


def _from_raw(cls, memory, base=None):
    if cls is None:
        return None
    obj = cls._from_memory(memory, base)
    if cls is py_object or cls.__dict__.get('_direct_', False):
        return obj.value
    return obj


def _data_keeper(value):
    # Dependencies of a write into unmanaged memory are retained by the root
    # CData object, as ctypes._objects does. Managed destinations retain them
    # on the allocation containing the written bytes instead.
    while value._b_base_ is not None:
        value = value._b_base_
    return value._mem


def _store(cls, memory, value, offset=0, keeper=None):
    if not isinstance(value, cls):
        if cls._kind_ == 'struct' and isinstance(value, tuple):
            value = cls(*value)
        elif cls._kind_ in ('scalar', 'pointer'):
            value = cls(value)
        else:
            raise TypeError('incompatible C value')
    _ffi.write(memory, offset, _ffi.read(value._mem, 0, sizeof(cls)))
    _ffi.keep(memory, value._mem, keeper)


def _argument(cls, value):
    if cls is int or cls is bool:
        return _argument(c_int, value)
    if cls is bytes:
        return _argument(c_char_p, value)
    if value is None and not hasattr(cls, '_kind_'):
        return _argument(c_void_p, None)
    if not hasattr(cls, '_kind_'):
        _ffi.register_finalizer(value)
        value = cls.from_param(value)
        return _argument(type(value), value)
    if cls is not py_object and hasattr(value, '_as_parameter_'):
        _ffi.register_finalizer(value)
        return _argument(cls, value._as_parameter_)
    if cls is py_object:
        value = py_object(value)
    elif issubclass(cls, _Pointer):
        if value is None:
            value = cls()
        elif isinstance(value, cls._type_):
            value = pointer(value)
        elif isinstance(value, Array) or isinstance(value, c_void_p):
            value = cast(byref(value) if isinstance(value, Array) else value, cls)
        elif not isinstance(value, cls):
            raise TypeError('incompatible pointer argument')
    elif cls is c_void_p and isinstance(value, _CData):
        value = c_void_p(addressof(value) if isinstance(value, Array) else _address_value(value))
    elif isinstance(value, cls):
        pass
    elif hasattr(value, '_as_parameter_'):
        return _argument(cls, value._as_parameter_)
    else:
        value = cls.from_param(value)
    return _spec(cls), value._mem


class _Function:
    def __init__(self, library, address):
        self._library = library
        self._address = address
        self.argtypes = None
        self.restype = c_int
        self.errcheck = None

    def __call__(self, *values):
        if self.argtypes is None and values:
            raise NotImplementedError('ctypes calls with arguments require explicit argtypes')
        argtypes = self.argtypes or []
        if len(values) != len(argtypes):
            raise TypeError('C argument count mismatch')
        args = [_argument(t, v) for t, v in zip(argtypes, values)]
        result_type = self.restype
        convert = result_type is not None and not hasattr(result_type, '_kind_')
        if convert:
            result_type = c_int
        raw = _ffi.call(self._address, _spec(result_type),
                        [t for t, m in args], [m for t, m in args])
        for value in values:
            if isinstance(value, _CFuncPtr) and hasattr(value, '_callback'):
                _ffi.check_callback(value._callback)
        result = _from_raw(result_type, raw)
        if convert:
            result = self.restype(result)
        if self.errcheck is not None:
            return self.errcheck(result, self, values)
        return result


class CDLL:
    def __init__(self, name, mode=0, handle=None, use_errno=False, use_last_error=False):
        if handle is not None or use_errno or use_last_error or mode:
            raise NotImplementedError('ctypes library handle, flags and errno overrides are not supported')
        self._library = _ffi.library(name)

    def __getattr__(self, name):
        function = _Function(self, _ffi.symbol(self._library, name))
        setattr(self, name, function)
        return function


class _Loader:
    def LoadLibrary(self, name):
        return CDLL(name)


cdll = _Loader()


class _CFuncPtr(_CData):
    _kind_ = 'function'
    _abi_ = 'pointer'
    _format_ = 'P'
    _value_kind_ = 'address'
    _direct_ = False

    def __init__(self, function):
        self._mem = _ffi.allocate(_ffi.pointer_size)
        if not callable(function):
            raise TypeError('C callback requires a callable')
        cls = type(self)
        def invoke(*raw):
            args = [_from_raw(t, m) for t, m in zip(cls._argtypes_, raw)]
            result = function(*args)
            if cls._restype_ is None:
                return None
            return _argument(cls._restype_, result)[1]
        address, callback = _ffi.callback(_spec(cls._restype_),
                                         [_spec(t) for t in cls._argtypes_], invoke)
        _set_address(self, address)
        self._callback = callback
        _ffi.keep(self._mem, callback)


def CFUNCTYPE(restype, *argtypes, **kwargs):
    if kwargs:
        raise NotImplementedError('ctypes callback flags are not supported')
    key = (restype, argtypes)
    if key not in _callbacks:
        _callbacks[key] = _CTypeMeta('CFunctionType', (_CFuncPtr,),
                                    {'_restype_': restype, '_argtypes_': argtypes})
    return _callbacks[key]


def create_string_buffer(value, size=None):
    if isinstance(value, int):
        return (c_char * value)()
    size = len(value) + 1 if size is None else size
    if size < len(value):
        raise ValueError('byte string too long')
    result = (c_char * size)()
    _ffi.write(result._mem, 0, value)
    return result


def string_at(address, size=-1):
    if not isinstance(address, int):
        address = cast(address, c_void_p).value
    if size < 0:
        return _ffi.string(address)
    return _ffi.read(_ffi.view(address, size, None), 0, size)
