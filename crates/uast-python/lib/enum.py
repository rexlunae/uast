"""Python's enum: classes whose members are the named values defined in
their bodies."""


class auto:
    _counter = [0]

    def __init__(self):
        auto._counter[0] += 1
        self._order = auto._counter[0]
        self.value = None


def _is_member(name, value):
    if name.startswith("_"):
        return False
    if callable(value) and not isinstance(value, auto):
        return False
    if isinstance(value, (staticmethod, classmethod, property)):
        return False
    return True


class EnumMeta(type):
    def __new__(mcs, name, bases, namespace, **keywords):
        names = [(k, v) for k, v in namespace.items() if _is_member(k, v)]
        if not names or "_enum_base" in namespace:
            namespace.setdefault("_member_map_", {})
            namespace.setdefault("_member_names_", [])
            namespace.setdefault("_value2member_map_", {})
            return type.__new__(mcs, name, bases, namespace)
        for key, _ in names:
            del namespace[key]
        namespace["_member_map_"] = {}
        namespace["_member_names_"] = []
        namespace["_value2member_map_"] = {}
        cls = type.__new__(mcs, name, bases, namespace)
        last = None
        count = 0
        for key, value in names:
            if isinstance(value, auto):
                value = cls._generate_next_value_(key, 1, count, last)
            if key in cls._member_map_:
                raise TypeError("%r already defined as %r" % (key, cls._member_map_[key]))
            # A typed enum's member takes the value its member type makes of
            # the declaration: `A = '2'` in an IntEnum has the value 2, and
            # is what `Code(2)` finds and what another `2` aliases. The
            # declaration itself is what `__init__` is given.
            member_value = _member_value(cls, value)
            alias = cls._value2member_map_.get(member_value) if _hashable(member_value) else None
            if alias is not None:
                member = alias
            else:
                member = _new_member(cls, value)
                arguments = value if isinstance(value, tuple) and cls._init_takes_tuple() else (value,)
                if "__init__" in cls.__dict__ or _defines_init(cls):
                    member._value_ = member_value
                    member._name_ = key
                    cls.__init__(member, *arguments)
                member._value_ = member_value
                member._name_ = key
                cls._member_names_.append(key)
                if _hashable(member_value):
                    cls._value2member_map_[member_value] = member
            cls._member_map_[key] = member
            setattr(cls, key, member)
            last = value
            count += 1
        return cls

    def __iter__(cls):
        return iter([cls._member_map_[name] for name in cls._member_names_])

    def __reversed__(cls):
        return iter([cls._member_map_[name] for name in reversed(cls._member_names_)])

    def __len__(cls):
        return len(cls._member_names_)

    def __getitem__(cls, name):
        return cls._member_map_[name]

    def __contains__(cls, value):
        if isinstance(value, cls):
            return True
        return value in cls._value2member_map_

    @property
    def __members__(cls):
        return dict(cls._member_map_)


EnumType = EnumMeta


def _hashable(value):
    try:
        hash(value)
        return True
    except TypeError:
        return False


def _member_type(cls):
    """The built-in type an enumeration's members are values of (`int`
    for an IntEnum), or `object`."""
    for kind in (int, str, float, bytes):
        if issubclass(cls, kind):
            return kind
    return object


def _new_member(cls, value):
    """A new member of `cls`, a value of its member type as CPython makes
    one with `int.__new__(cls, value)`."""
    kind = _member_type(cls)
    if kind is object:
        return object.__new__(cls)
    return kind.__new__(cls, value)


def _member_value(cls, value):
    """The value a member declared as `value` has: the one its member type
    makes of it (`IntEnum` `A = '2'` has 2), or the declaration itself for
    a plain `Enum`, which is also what `__init__` is given."""
    kind = _member_type(cls)
    if kind is object:
        return value
    try:
        return kind.__new__(kind, value)
    except Exception:
        return value


def _defines_init(cls):
    for base in cls.__mro__:
        if base is Enum or base is object:
            return False
        if "__init__" in base.__dict__:
            return True
    return False


class Enum(metaclass=EnumMeta):
    _enum_base = True

    @classmethod
    def _init_takes_tuple(cls):
        return _defines_init(cls)

    @staticmethod
    def _generate_next_value_(name, start, count, last_values):
        if last_values is None or not isinstance(last_values, int):
            return start + count
        return last_values + 1

    @classmethod
    def _missing_(cls, value):
        return None

    def __new__(cls, value):
        if isinstance(value, cls):
            return value
        found = cls._value2member_map_.get(value) if _hashable(value) else None
        if found is not None:
            return found
        for member in cls._member_map_.values():
            if member._value_ == value:
                return member
        found = cls._missing_(value)
        if found is not None:
            return found
        raise ValueError("%r is not a valid %s" % (value, cls.__name__))

    @property
    def name(self):
        return self._name_

    @property
    def value(self):
        return self._value_

    def __repr__(self):
        if self._name_ is None:
            # A flag of no members' bits, as CPython prints it.
            return "<%s: %r>" % (type(self).__name__, self._value_)
        return "<%s.%s: %r>" % (type(self).__name__, self._name_, self._value_)

    def __str__(self):
        return "%s.%s" % (type(self).__name__, self._name_)

    def __format__(self, spec):
        return format(str(self), spec)

    def __hash__(self):
        return hash(self._name_)

    def __reduce_ex__(self, protocol):
        return (type(self), (self._value_,))


class ReprEnum(Enum):
    """An enumeration whose members print as the values of their member
    type do, while their repr stays the enumeration's."""
    _enum_base = True

    def __str__(self):
        return _member_type(type(self)).__repr__(self._value_)

    def __format__(self, spec):
        return format(self._value_, spec)


class IntEnum(int, ReprEnum):
    """An enumeration whose members are ints, as CPython's are."""
    _enum_base = True
    __new__ = Enum.__new__

    def __reduce_ex__(self, protocol):
        return (type(self), (self._value_,))


class StrEnum(str, ReprEnum):
    """An enumeration whose members are strings, as CPython's are."""
    _enum_base = True
    __new__ = Enum.__new__

    @staticmethod
    def _generate_next_value_(name, start, count, last_values):
        return name.lower()

    def __str__(self):
        return self._value_

    def __reduce_ex__(self, protocol):
        return (type(self), (self._value_,))


class Flag(Enum):
    _enum_base = True

    @staticmethod
    def _generate_next_value_(name, start, count, last_values):
        if last_values is None:
            return 1
        high = 1
        while high <= last_values:
            high = high * 2
        return high

    @classmethod
    def _missing_(cls, value):
        if not isinstance(value, int):
            return None
        if value < 0 and _member_type(cls) is int:
            # A negative value of an int flag stands for the bits the
            # flag's members span, as CPython's KEEP boundary takes it.
            value = _all_bits(cls) + 1 + value
        member = _new_member(cls, value)
        member._value_ = value
        # A combination is named for the one-bit members it holds, as
        # CPython names it: `A|B`.
        parts = [m._name_ for m in cls
                 if m._value_ and m._value_ & (m._value_ - 1) == 0
                 and value & m._value_ == m._value_]
        member._name_ = "|".join(parts) if parts else None
        return member

    def __contains__(self, other):
        return other._value_ & self._value_ == other._value_

    def _operand(self, other):
        if isinstance(other, type(self)):
            return other._value_
        kind = _member_type(type(self))
        if kind is not object and isinstance(other, kind):
            return other
        return None

    def __or__(self, other):
        value = self._operand(other)
        if value is None:
            return NotImplemented
        return type(self)(self._value_ | value)

    def __and__(self, other):
        value = self._operand(other)
        if value is None:
            return NotImplemented
        return type(self)(self._value_ & value)

    def __xor__(self, other):
        value = self._operand(other)
        if value is None:
            return NotImplemented
        return type(self)(self._value_ ^ value)

    __ror__ = __or__
    __rand__ = __and__
    __rxor__ = __xor__

    def __invert__(self):
        if _member_type(type(self)) is int:
            return type(self)(~self._value_)
        return type(self)(_single_bits(type(self)) & ~self._value_)

    def __bool__(self):
        return bool(self._value_)


def _single_bits(cls):
    """The bits of the members of a flag that are one bit each."""
    bits = 0
    for member in cls:
        value = member._value_
        if value and value & (value - 1) == 0:
            bits |= value
    return bits


def _all_bits(cls):
    """Every bit up to the highest of a flag's members."""
    mask = 0
    for member in cls:
        mask |= member._value_
    return (1 << mask.bit_length()) - 1


class IntFlag(int, ReprEnum, Flag):
    """A flag whose members are ints, as CPython's are."""
    _enum_base = True
    __new__ = Enum.__new__

    def __reduce_ex__(self, protocol):
        return (type(self), (self._value_,))


def unique(enumeration):
    return enumeration


def verify(*checks):
    def decorate(enumeration):
        return enumeration
    return decorate
