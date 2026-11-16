import types


class Raising:
    @property
    def __mro_entries__(self):
        raise ValueError('not now')


class Missing:
    @property
    def __mro_entries__(self):
        raise AttributeError('none here')


class Entries:
    def __mro_entries__(self, bases):
        return (dict,)


print(types.resolve_bases((Entries(), int)))
missing = Missing()
print(types.resolve_bases((missing, int)) == (missing, int))
try:
    types.resolve_bases((Raising(), int))
except ValueError as e:
    print('ValueError:', e)


class Numbered:
    def __dir__(self):
        return [3, 1, 2]


class Mixed:
    def __dir__(self):
        return ['b', 1]


class Tupled:
    def __dir__(self):
        return ('b', 'a')


print(dir(Numbered()), dir(Tupled()))
try:
    dir(Mixed())
except TypeError as e:
    print('TypeError:', e)


# A class whose metaclass has a __dir__ lists what that gives.
class Listing(type):
    def __dir__(cls):
        return ['zeta', 'alpha', cls.__name__]


class Listed(metaclass=Listing):
    member = 1


class Further(Listed):
    pass


print(dir(Listed), dir(Further))

# A package's spec with no loader makes a namespace package.
from importlib.machinery import ModuleSpec
from importlib.util import module_from_spec

spec = ModuleSpec('spread', None, is_package=True)
spec.submodule_search_locations.append('/somewhere')
spread = module_from_spec(spec)
print(type(spread.__loader__).__name__, spread.__file__, spread.__path__,
      spread.__package__, spec.loader is spread.__loader__)
plain = module_from_spec(ModuleSpec('plain', None))
print(plain.__loader__, hasattr(plain, '__file__'), hasattr(plain, '__path__'))


# The metaclass's __dir__ is bound as any special method is: a static
# method gets nothing, a class method the metaclass, a property's value
# is what is called.
class StaticListing(type):
    @staticmethod
    def __dir__():
        return ['visible']


class ClassListing(type):
    @classmethod
    def __dir__(meta):
        return [meta.__name__]


class PropertyListing(type):
    @property
    def __dir__(cls):
        return lambda: ['from', cls.__name__]


class ByStatic(metaclass=StaticListing):
    pass


class ByClass(metaclass=ClassListing):
    pass


class ByProperty(metaclass=PropertyListing):
    pass


print(dir(ByStatic), dir(ByClass), dir(ByProperty))
