"""Python's typing: the names type hints are written with.

Hints describe a program; they do not change what it does. Each name
here is something hints can be built from (subscripted, combined with
`|`, called) and nothing more, but for the classes a program derives
from: Generic, Protocol and NamedTuple."""

import collections

TYPE_CHECKING = False


class _Special:
    def __init__(self, name):
        self._name = name

    def __getitem__(self, parameters):
        return _Special(self._name + "[...]")

    def __call__(self, *arguments, **keywords):
        if arguments:
            return arguments[0]
        return None

    def __or__(self, other):
        return _Special("Union")

    def __ror__(self, other):
        return _Special("Union")

    def __repr__(self):
        return "typing." + self._name

    def __mro_entries__(self, bases):
        return (object,)


Any = _Special("Any")
NoReturn = _Special("NoReturn")
Never = _Special("Never")
Self = _Special("Self")
LiteralString = _Special("LiteralString")
ClassVar = _Special("ClassVar")
Final = _Special("Final")
Union = _Special("Union")
Optional = _Special("Optional")
Literal = _Special("Literal")
Annotated = _Special("Annotated")
TypeAlias = _Special("TypeAlias")
TypeGuard = _Special("TypeGuard")
Concatenate = _Special("Concatenate")
Unpack = _Special("Unpack")
Required = _Special("Required")
NotRequired = _Special("NotRequired")
Callable = _Special("Callable")
Tuple = _Special("Tuple")
List = _Special("List")
Dict = _Special("Dict")
DefaultDict = _Special("DefaultDict")
OrderedDict = _Special("OrderedDict")
Counter = _Special("Counter")
ChainMap = _Special("ChainMap")
Set = _Special("Set")
FrozenSet = _Special("FrozenSet")
Type = _Special("Type")
Iterable = _Special("Iterable")
Iterator = _Special("Iterator")
Generator = _Special("Generator")
Reversible = _Special("Reversible")
Container = _Special("Container")
Collection = _Special("Collection")
Sequence = _Special("Sequence")
MutableSequence = _Special("MutableSequence")
Mapping = _Special("Mapping")
MutableMapping = _Special("MutableMapping")
AbstractSet = _Special("AbstractSet")
MutableSet = _Special("MutableSet")
KeysView = _Special("KeysView")
ItemsView = _Special("ItemsView")
ValuesView = _Special("ValuesView")
Hashable = _Special("Hashable")
Sized = _Special("Sized")
Awaitable = _Special("Awaitable")
Coroutine = _Special("Coroutine")
AsyncIterable = _Special("AsyncIterable")
AsyncIterator = _Special("AsyncIterator")
AsyncGenerator = _Special("AsyncGenerator")
ContextManager = _Special("ContextManager")
AsyncContextManager = _Special("AsyncContextManager")
Pattern = _Special("Pattern")
Match = _Special("Match")
IO = _Special("IO")
TextIO = _Special("TextIO")
BinaryIO = _Special("BinaryIO")
SupportsInt = _Special("SupportsInt")
SupportsFloat = _Special("SupportsFloat")
SupportsIndex = _Special("SupportsIndex")
SupportsAbs = _Special("SupportsAbs")
SupportsBytes = _Special("SupportsBytes")
SupportsRound = _Special("SupportsRound")
AnyStr = _Special("AnyStr")
Text = str
ByteString = bytes


class TypeVar:
    def __init__(self, name, *constraints, bound=None, covariant=False,
                 contravariant=False, infer_variance=False, default=None):
        self.__name__ = name
        self.__constraints__ = constraints
        self.__bound__ = bound

    def __or__(self, other):
        return Union

    def __ror__(self, other):
        return Union

    def __repr__(self):
        return "~" + self.__name__


class ParamSpec(TypeVar):
    args = Any
    kwargs = Any


class TypeVarTuple(TypeVar):
    pass


class Generic:
    def __class_getitem__(cls, parameters):
        return cls


class Protocol(Generic):
    pass


class _NamedTupleMeta(type):
    def __new__(mcs, name, bases, namespace):
        if name == "NamedTuple":
            return type.__new__(mcs, name, bases, namespace)
        fields = list(namespace.get("__annotations__", {}))
        defaults = [namespace[f] for f in fields if f in namespace]
        made = collections.namedtuple(name, fields, defaults=defaults)
        for key, value in namespace.items():
            if key not in fields and not key.startswith("__"):
                setattr(made, key, value)
        return made


class NamedTuple(metaclass=_NamedTupleMeta):
    pass


class TypedDict:
    pass


def NewType(name, base):
    def new_type(value):
        return value
    new_type.__name__ = name
    return new_type


def cast(kind, value):
    return value


def assert_type(value, kind):
    return value


def assert_never(value):
    raise AssertionError("expected code to be unreachable")


def reveal_type(value):
    return value


def overload(function):
    return function


def final(thing):
    return thing


def override(function):
    return function


def no_type_check(thing):
    return thing


def runtime_checkable(cls):
    return cls


def get_type_hints(thing, globalns=None, localns=None, include_extras=False):
    return dict(getattr(thing, "__annotations__", {}))


def get_origin(hint):
    return None


def get_args(hint):
    return ()
