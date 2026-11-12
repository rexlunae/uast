"""Python's abc: abstract base classes, which a class can be registered
with, so that isinstance takes its instances as theirs."""


def abstractmethod(function):
    function.__isabstractmethod__ = True
    return function


def abstractclassmethod(function):
    return classmethod(function)


def abstractstaticmethod(function):
    return staticmethod(function)


def abstractproperty(function):
    return property(function)


class ABCMeta(type):
    def __new__(mcs, name, bases, namespace, **keywords):
        namespace["_abc_registry"] = []
        namespace["_abc_subclasses"] = []
        # The definition's keywords go on to the bases' __init_subclass__.
        cls = type.__new__(mcs, name, bases, namespace, **keywords)
        # The abstract methods it declares, and those of its bases that it
        # leaves abstract: while there are any, the class is abstract.
        abstracts = set()
        for key, value in namespace.items():
            if getattr(value, "__isabstractmethod__", False):
                abstracts.add(key)
        for base in bases:
            for key in getattr(base, "__abstractmethods__", ()):
                if getattr(getattr(cls, key, None), "__isabstractmethod__", False):
                    abstracts.add(key)
        cls.__abstractmethods__ = frozenset(abstracts)
        # Each abstract base knows the abstract classes derived from it,
        # so that what is registered with those counts for it too.
        for base in bases:
            derived = base.__dict__.get("_abc_subclasses")
            if derived is not None:
                derived.append(cls)
        return cls

    def register(cls, subclass):
        cls._abc_registry.append(subclass)
        return subclass

    def __instancecheck__(cls, instance):
        return cls.__subclasscheck__(type(instance)) or cls._abc_check(instance)

    def __subclasscheck__(cls, subclass):
        for registered in cls._abc_registry:
            if subclass is registered or issubclass(subclass, registered):
                return True
        for derived in cls._abc_subclasses:
            if issubclass(subclass, derived):
                return True
        return False

    def _abc_check(cls, instance):
        return False


class ABC(metaclass=ABCMeta):
    pass


def get_cache_token():
    return 0


def update_abstractmethods(cls):
    if not hasattr(cls, "__abstractmethods__"):
        return cls
    abstracts = set()
    for key, value in cls.__dict__.items():
        if getattr(value, "__isabstractmethod__", False):
            abstracts.add(key)
    for base in cls.__bases__:
        for key in getattr(base, "__abstractmethods__", ()):
            if getattr(getattr(cls, key, None), "__isabstractmethod__", False):
                abstracts.add(key)
    cls.__abstractmethods__ = frozenset(abstracts)
    return cls
