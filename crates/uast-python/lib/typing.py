"""Python's typing: the names type hints are written with.

Hints describe a program; they do not change what it does. Each name
here is something hints can be built from (subscripted, combined with
`|`, called) and nothing more, but for the classes a program derives
from: Generic, Protocol and NamedTuple."""

import collections
import collections.abc

TYPE_CHECKING = False


class _Special:
    def __init__(self, name):
        self._name = name

    def __getitem__(self, parameters):
        if not isinstance(parameters, tuple):
            parameters = (parameters,)
        if self._name == "Optional":
            return _GenericAlias(Union, parameters + (type(None),), "Optional")
        if self._name == "Annotated":
            # Stands for the type it annotates, with what is said of it;
            # an annotated type annotated again is one, its metadata joined.
            origin, metadata = parameters[0], parameters[1:]
            inner = getattr(origin, "__metadata__", None)
            if isinstance(origin, _GenericAlias) and inner is not None:
                origin, metadata = origin.__origin__, inner + metadata
            alias = _GenericAlias(origin, (origin,), "Annotated")
            alias.__metadata__ = metadata
            return alias
        return _GenericAlias(_ORIGINS.get(self._name, self), parameters, self._name)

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


class _GenericAlias(_Special):
    """A hint with parameters, `List[int]` or `ClassVar[str]`: what it is
    a parameterized form of (`__origin__`) and the parameters
    (`__args__`), which is what code that reads hints (dataclasses,
    `get_origin`, `get_args`) looks at."""

    def __init__(self, origin, args, name):
        self._name = name
        self.__origin__ = origin
        self.__args__ = args

    def __getitem__(self, parameters):
        if not isinstance(parameters, tuple):
            parameters = (parameters,)
        return _GenericAlias(self.__origin__, parameters, self._name)

    def __eq__(self, other):
        return (isinstance(other, _GenericAlias)
                and self.__origin__ == other.__origin__
                and self.__args__ == other.__args__
                and getattr(self, "__metadata__", None)
                == getattr(other, "__metadata__", None))

    def __hash__(self):
        # What equality compares, with lists (`Callable[[int], str]`'s
        # parameters) as tuples.
        return hash((self.__origin__, _hashable(self.__args__),
                     _hashable(getattr(self, "__metadata__", None))))

    def __repr__(self):
        return "typing." + self._name + "[...]"

    def __mro_entries__(self, bases):
        if isinstance(self.__origin__, type):
            return (self.__origin__,)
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

def _hashable(value):
    if isinstance(value, (list, tuple)):
        return tuple(_hashable(v) for v in value)
    return value


# What a parameterized hint stands for, where that is a class.
_ORIGINS = {
    "Tuple": tuple,
    "List": list,
    "Dict": dict,
    "DefaultDict": collections.defaultdict,
    "OrderedDict": collections.OrderedDict,
    "Counter": collections.Counter,
    "ChainMap": collections.ChainMap,
    "Set": set,
    "FrozenSet": frozenset,
    "Type": type,
    "Callable": collections.abc.Callable,
    "AbstractSet": collections.abc.Set,
}
for _name in ("Iterable", "Iterator", "Generator", "Reversible", "Container",
              "Collection", "Sequence", "MutableSequence", "Mapping",
              "MutableMapping", "MutableSet", "KeysView", "ItemsView",
              "ValuesView", "Hashable", "Sized", "Awaitable", "Coroutine",
              "AsyncIterable", "AsyncIterator", "AsyncGenerator"):
    _ORIGINS[_name] = getattr(collections.abc, _name)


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


def _field(at):
    return property(lambda self: self[at])


class _NamedTupleMeta(type):
    """`class P(NamedTuple)` makes a class deriving from tuple, with a
    property for each annotated field and the class's own methods."""

    def __new__(mcs, name, bases, namespace):
        if name == "NamedTuple":
            return type.__new__(mcs, name, bases, namespace)
        fields = tuple(namespace.get("__annotations__", {}))
        defaults = {f: namespace[f] for f in fields if f in namespace}

        def __new__(cls, *args, **kwargs):
            if len(args) > len(fields):
                raise TypeError(
                    "%s takes %d positional arguments but %d were given"
                    % (name, len(fields), len(args))
                )
            values = list(args)
            for field in fields[len(args):]:
                if field in kwargs:
                    values.append(kwargs.pop(field))
                elif field in defaults:
                    values.append(defaults[field])
                else:
                    raise TypeError("%s() missing argument: %r" % (name, field))
            if kwargs:
                raise TypeError("%s() got an unexpected keyword argument %r" % (name, list(kwargs)[0]))
            return tuple.__new__(cls, values)

        def __repr__(self):
            shown = ", ".join("%s=%r" % (f, v) for f, v in zip(fields, self))
            return "%s(%s)" % (name, shown)

        def _asdict(self):
            return dict(zip(fields, self))

        def _replace(self, **changes):
            return type(self)(*[changes.pop(f, v) for f, v in zip(fields, self)])

        def __getnewargs__(self):
            return tuple(self)

        members = {
            "__new__": __new__,
            "__repr__": __repr__,
            "_asdict": _asdict,
            "_replace": _replace,
            "__getnewargs__": __getnewargs__,
            "_fields": fields,
            "_field_defaults": defaults,
        }
        for key, value in namespace.items():
            if key not in fields:
                members[key] = value
        for at, field in enumerate(fields):
            members[field] = _field(at)
        return type(name, (tuple,), members)


class NamedTuple(metaclass=_NamedTupleMeta):
    pass


def _qualifier(annotation, module=None):
    """`Required` or `NotRequired` when `annotation` is one of them
    given a type, under any `Annotated`; otherwise None. A class body's
    annotation is kept as its text here: its names are looked up in the
    module the class is in, so that an alias (`NotRequired as NR`) is
    what it names, as CPython evaluates it."""
    while isinstance(annotation, _GenericAlias) and getattr(annotation, "__metadata__", None) is not None:
        annotation = annotation.__origin__
    origin = getattr(annotation, "__origin__", None)
    if origin is Required or origin is NotRequired:
        return origin
    if not isinstance(annotation, str):
        return None
    text = annotation.strip()
    while "[" in text:
        head, text = text.split("[", 1)
        named = _named(head.strip(), module)
        if named is None:
            # Not found: by the name written.
            named = {"Required": Required, "NotRequired": NotRequired,
                     "Annotated": Annotated}.get(head.strip().rsplit(".", 1)[-1])
        if named is Annotated:
            continue
        if named is Required or named is NotRequired:
            return named
        return None
    return None


def _named(text, module):
    """What the dotted name `text` is in `module`, or None."""
    if module is None:
        return None
    value = module
    for part in text.split("."):
        value = getattr(value, part, None)
        if value is None:
            return None
    return value


class _TypedDictMeta(type):
    """`class D(TypedDict, total=False)` makes a class whose calls give
    plain dicts, as CPython's do; `total` says whether every key is
    required."""

    def __new__(mcs, name, bases, namespace, total=True, **kwargs):
        def __new__(cls, *args, **kwargs):
            return dict(*args, **kwargs)

        namespace["__new__"] = __new__
        cls = type.__new__(mcs, name, bases, namespace)
        annotations = {}
        for base in bases:
            annotations.update(getattr(base, "__annotations__", {}))
        annotations.update(namespace.get("__annotations__", {}))
        cls.__annotations__ = annotations
        cls.__total__ = total
        keys = frozenset(namespace.get("__annotations__", {}))
        required = set()
        optional = set()
        for base in bases:
            required |= getattr(base, "__required_keys__", frozenset())
            optional |= getattr(base, "__optional_keys__", frozenset())
        import sys
        module = sys.modules.get(namespace.get("__module__"))
        for key in keys:
            # `Required[T]` and `NotRequired[T]` say so for their key, over
            # what `total` says.
            origin = _qualifier(namespace["__annotations__"][key], module)
            if origin is Required or (origin is not NotRequired and total):
                required.add(key)
                optional.discard(key)
            else:
                optional.add(key)
                required.discard(key)
        cls.__required_keys__ = frozenset(required)
        cls.__optional_keys__ = frozenset(optional)
        return cls

    # What a TypedDict makes is a plain dict: no value is one of its own.
    def __instancecheck__(cls, instance):
        raise TypeError("TypedDict does not support instance and class checks")

    def __subclasscheck__(cls, subclass):
        raise TypeError("TypedDict does not support instance and class checks")


class TypedDict(metaclass=_TypedDictMeta):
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
    if not isinstance(hint, _GenericAlias):
        return None
    if getattr(hint, "__metadata__", None) is not None:
        return Annotated
    return hint.__origin__


def get_args(hint):
    if not isinstance(hint, _GenericAlias):
        return ()
    metadata = getattr(hint, "__metadata__", None)
    if metadata is not None:
        return (hint.__origin__,) + metadata
    return hint.__args__
