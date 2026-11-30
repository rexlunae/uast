"""Python's inspect, for what programs ask of their own functions, classes
and modules."""

import sys
import types


def isclass(value):
    return isinstance(value, type)


def isabstract(value):
    return isinstance(value, type) and bool(getattr(value, "__abstractmethods__", ()))


def isfunction(value):
    return isinstance(value, types.FunctionType)


def ismethod(value):
    return isinstance(value, types.MethodType)


def isbuiltin(value):
    return isinstance(value, types.BuiltinFunctionType)


def isroutine(value):
    return isfunction(value) or ismethod(value) or isbuiltin(value)


def ismodule(value):
    return isinstance(value, types.ModuleType)


def isgenerator(value):
    return isinstance(value, types.GeneratorType)


def isgeneratorfunction(value):
    return False


def iscoroutine(value):
    return False


def iscoroutinefunction(value):
    return False


def isasyncgenfunction(value):
    return False


def isawaitable(value):
    return hasattr(value, "__await__")


def getmodule(value, filename=None):
    if ismodule(value):
        return value
    name = getattr(value, "__module__", None)
    if name is None:
        return None
    return sys.modules.get(name)


def getfile(value):
    if ismodule(value):
        found = value.get("__file__") if isinstance(value, dict) else getattr(value, "__file__", None)
        if found:
            return found
        raise TypeError("{!r} is a built-in module".format(value))
    if isclass(value):
        return getfile(getmodule(value))
    if ismethod(value):
        value = value.__func__
    if isfunction(value):
        return value.__code__.co_filename
    raise TypeError("module, class, method or function expected")


def getsourcefile(value):
    return getfile(value)


def getsourcelines(value):
    path = getfile(value)
    with open(path) as f:
        lines = f.readlines()
    if ismodule(value):
        return lines, 0
    if isfunction(value):
        first = value.__code__.co_firstlineno
        return lines[first - 1:], first
    return lines, 0


def getsource(value):
    lines, _ = getsourcelines(value)
    return "".join(lines)


def getdoc(value):
    return getattr(value, "__doc__", None)


def getmro(cls):
    return cls.__mro__


def unwrap(function, stop=None):
    while hasattr(function, "__wrapped__"):
        if stop is not None and stop(function):
            break
        function = function.__wrapped__
    return function


def get_annotations(obj, *, globals=None, locals=None, eval_str=False):
    if isinstance(obj, type):
        # A class's own annotations, not those it inherits. A type with
        # no namespace to read (a built-in one here) has none, as
        # CPython's `get_annotations` takes it.
        namespace = getattr(obj, '__dict__', None)
        if namespace and hasattr(namespace, 'get'):
            found = namespace.get('__annotations__', None)
        else:
            found = None
    else:
        found = getattr(obj, '__annotations__', None)
    if found is None:
        return {}
    if not isinstance(found, dict):
        raise ValueError(f'{obj!r}.__annotations__ is neither a dict nor None')
    return dict(found)


def signature(obj, *, follow_wrapped=True, globals=None, locals=None, eval_str=False):
    # What a callable's parameters are is not kept where this can read it.
    raise ValueError(f'no signature found for {obj!r}')
