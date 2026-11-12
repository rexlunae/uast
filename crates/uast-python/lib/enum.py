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
            alias = cls._value2member_map_.get(value) if _hashable(value) else None
            if alias is not None:
                member = alias
            else:
                member = object.__new__(cls)
                arguments = value if isinstance(value, tuple) and cls._init_takes_tuple() else (value,)
                if "__init__" in cls.__dict__ or _defines_init(cls):
                    member._value_ = value
                    member._name_ = key
                    cls.__init__(member, *arguments)
                member._value_ = value
                member._name_ = key
                cls._member_names_.append(key)
                if _hashable(value):
                    cls._value2member_map_[value] = member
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
        return "<%s.%s: %r>" % (type(self).__name__, self._name_, self._value_)

    def __str__(self):
        return "%s.%s" % (type(self).__name__, self._name_)

    def __format__(self, spec):
        return format(str(self), spec)

    def __hash__(self):
        return hash(self._name_)

    def __reduce_ex__(self, protocol):
        return (type(self), (self._value_,))


class IntEnum(Enum):
    _enum_base = True

    def __int__(self):
        return self._value_

    def __index__(self):
        return self._value_

    def __eq__(self, other):
        if isinstance(other, Enum):
            return self is other
        return self._value_ == other

    def __ne__(self, other):
        return not self.__eq__(other)

    def __lt__(self, other):
        return self._value_ < int(other)

    def __le__(self, other):
        return self._value_ <= int(other)

    def __gt__(self, other):
        return self._value_ > int(other)

    def __ge__(self, other):
        return self._value_ >= int(other)

    def __hash__(self):
        return hash(self._value_)

    def __str__(self):
        return str(self._value_)


class StrEnum(Enum):
    _enum_base = True

    @staticmethod
    def _generate_next_value_(name, start, count, last_values):
        return name.lower()

    def __eq__(self, other):
        if isinstance(other, Enum):
            return self is other
        return self._value_ == other

    def __hash__(self):
        return hash(self._value_)

    def __str__(self):
        return self._value_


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
        member = object.__new__(cls)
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

    def __or__(self, other):
        return type(self)(self._value_ | other._value_)

    def __and__(self, other):
        return type(self)(self._value_ & other._value_)

    def __xor__(self, other):
        return type(self)(self._value_ ^ other._value_)

    def __bool__(self):
        return bool(self._value_)


class IntFlag(Flag):
    _enum_base = True

    def __int__(self):
        return self._value_

    def __eq__(self, other):
        if isinstance(other, Enum):
            return self._value_ == other._value_
        return self._value_ == other

    def __hash__(self):
        return hash(self._value_)


def unique(enumeration):
    return enumeration


def verify(*checks):
    def decorate(enumeration):
        return enumeration
    return decorate
