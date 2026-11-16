import functools, itertools, operator, sys, types, builtins

def t(name, f):
    try:
        print(name, f())
    except Exception as e:
        print(name, 'RAISED', type(e).__name__, e)

PY34 = sys.version_info[0:2] >= (3, 4)
string_types = str,
integer_types = int,
class_types = type,
MAXSIZE = sys.maxsize
print(PY34, string_types, MAXSIZE > 2**31)
t('MethodType', lambda: types.MethodType.__name__)
get_method_function = operator.attrgetter("__func__")
get_function_code = operator.attrgetter("__code__")
class K:
    def m(self): return 5
t('attrgetter', lambda: get_method_function(K().m)(K()))
viewkeys = operator.methodcaller("keys")
t('methodcaller', lambda: sorted(viewkeys({'a': 1})))
import struct
int2byte = struct.Struct(">B").pack
del struct
t('int2byte', lambda: int2byte(65))
byte2int = operator.itemgetter(0)
indexbytes = operator.getitem
t('byte2int', lambda: (byte2int(b'AB'), indexbytes(b'AB', 1)))
exec_ = getattr(builtins, "exec")
exec_("""def raise_from(value, from_value):
    try:
        raise value from from_value
    finally:
        value = None
""")
t('exec defined', lambda: raise_from.__name__)
def check():
    try:
        raise_from(ValueError('a'), KeyError('b'))
    except ValueError as e:
        return type(e.__cause__).__name__
t('raise_from', check)
print_ = getattr(builtins, "print", None)
print_('printed', 1, sep='-')
wraps = functools.wraps
def deco(f):
    @wraps(f)
    def inner(*a): return f(*a)
    return inner
@deco
def named(): return 1
t('wraps', lambda: (named.__name__, named()))
def with_metaclass(meta, *bases):
    class metaclass(type):
        def __new__(cls, name, this_bases, d):
            if sys.version_info[:2] >= (3, 7):
                resolved_bases = types.resolve_bases(bases)
                if resolved_bases is not bases:
                    d['__orig_bases__'] = bases
            else:
                resolved_bases = bases
            return meta(name, resolved_bases, d)
        @classmethod
        def __prepare__(cls, name, this_bases):
            return meta.__prepare__(name, bases)
    return type.__new__(metaclass, 'temporary_class', (), {})
class Meta(type):
    pass
class Base(object):
    pass
class Made(with_metaclass(Meta, Base)):
    x = 1
t('with_metaclass', lambda: (type(Made).__name__, Made.__mro__[1].__name__, Made.x))
def add_metaclass(metaclass):
    def wrapper(cls):
        orig_vars = cls.__dict__.copy()
        slots = orig_vars.get('__slots__')
        if slots is not None:
            if isinstance(slots, str):
                slots = [slots]
            for slots_var in slots:
                orig_vars.pop(slots_var)
        orig_vars.pop('__dict__', None)
        orig_vars.pop('__weakref__', None)
        if hasattr(cls, '__qualname__'):
            orig_vars['__qualname__'] = cls.__qualname__
        return metaclass(cls.__name__, cls.__bases__, orig_vars)
    return wrapper
@add_metaclass(Meta)
class Added(object):
    y = 2
t('add_metaclass', lambda: (type(Added).__name__, Added.y))
def iteritems(d, **kw):
    return iter(d.items(**kw))
t('iteritems', lambda: list(iteritems({'a': 1})))
class Lazy(object):
    def __init__(self, name): self.name = name
    def __getattr__(self, attr):
        _module = sys.modules['os']
        value = getattr(_module, attr)
        setattr(self, attr, value)
        return value
import os
t('getattr', lambda: Lazy('x').sep)
t('text_type', lambda: str(5))


# A metaclass's __new__ that gives a class of a metaclass deriving from
# it: that class's own metaclass runs its __init__, once.
class Outer(type):
    inits = []

    def __new__(mcs, name, bases, d):
        if mcs is Outer and name == 'Switched':
            return Inner(name, bases, d)
        return super().__new__(mcs, name, bases, d)

    def __init__(cls, name, bases, d):
        Outer.inits.append(('Outer', name))


class Inner(Outer):
    def __init__(cls, name, bases, d):
        Outer.inits.append(('Inner', name))


class Plain(metaclass=Outer):
    pass


class Switched(metaclass=Outer):
    pass


t('own metaclass', lambda: (type(Plain).__name__, type(Switched).__name__, Outer.inits))


class Listed(object):
    def __dir__(self):
        return ['b', 'a', 'c']


t('dir', lambda: dir(Listed()))
t('types print', lambda: (str, int, dict, type(None).__name__))
class Entries(object):
    def __mro_entries__(self, bases):
        return (Base,)
t('resolve_bases', lambda: (types.resolve_bases((Entries(), Meta)) == (Base, Meta),
                           types.resolve_bases((Base,)) == (Base,)))
both = (Base, Meta)
t('resolve_bases same', lambda: types.resolve_bases(both) is both)
