"""Higher-order functions: partial application, caching, wrappers."""

WRAPPER_ASSIGNMENTS = ('__module__', '__name__', '__qualname__', '__doc__',
                       '__annotations__')
WRAPPER_UPDATES = ('__dict__',)


def update_wrapper(wrapper, wrapped, assigned=WRAPPER_ASSIGNMENTS,
                   updated=WRAPPER_UPDATES):
    for attr in assigned:
        try:
            setattr(wrapper, attr, getattr(wrapped, attr))
        except (AttributeError, TypeError):
            pass
    for attr in updated:
        try:
            getattr(wrapper, attr).update(getattr(wrapped, attr, {}))
        except (AttributeError, TypeError):
            pass
    try:
        wrapper.__wrapped__ = wrapped
    except (AttributeError, TypeError):
        pass
    return wrapper


def wraps(wrapped, assigned=WRAPPER_ASSIGNMENTS, updated=WRAPPER_UPDATES):
    def decorate(wrapper):
        return update_wrapper(wrapper, wrapped, assigned, updated)
    return decorate


class partial:

    # Made by `__new__`, as CPython's is, so that a class deriving from it
    # has its own `__init__` to itself. The class and the function are
    # taken by place only, so that any name (`func`, `self`) can be given
    # to the function.
    def __new__(*given, **keywords):
        if len(given) < 2:
            raise TypeError("type 'partial' takes at least one argument")
        cls, func, args = given[0], given[1], given[2:]
        if not callable(func):
            raise TypeError("the first argument must be callable")
        if isinstance(func, partial):
            args = func.args + args
            keywords = dict(func.keywords, **keywords)
            func = func.func
        self = object.__new__(cls)
        self.func = func
        self.args = args
        self.keywords = keywords
        return self

    def __call__(*given, **keywords):
        self, args = given[0], given[1:]
        merged = dict(self.keywords)
        merged.update(keywords)
        return self.func(*self.args, *args, **merged)

    def __repr__(self):
        shown = [repr(self.func)] + [repr(a) for a in self.args]
        shown += ['%s=%r' % (k, v) for k, v in self.keywords.items()]
        return 'functools.partial(%s)' % ', '.join(shown)

    # Copied and pickled as CPython's: made again from the function, then
    # given what it was made with, and the attributes the program gave it.
    def __reduce__(self):
        # Its own attributes, whatever its class says `__dict__` is, as
        # CPython's partial reads its own dictionary.
        from _pickle import own_fields
        given = {k: v for k, v in own_fields(self).items()
                 if k not in ('func', 'args', 'keywords')}
        return (type(self), (self.func,),
                (self.func, self.args, self.keywords, given or None))

    def __setstate__(self, state):
        if not isinstance(state, tuple):
            raise TypeError("argument to __setstate__ must be a tuple")
        if len(state) != 4:
            raise TypeError("invalid partial state")
        func, args, keywords, given = state
        if (not callable(func) or not isinstance(args, tuple)
                or (keywords is not None and not isinstance(keywords, dict))):
            raise TypeError("invalid partial state")
        # A tuple and a dict are kept as they are, shared with whatever
        # else holds them; one of a class deriving from them is made plain.
        if type(args) is not tuple:
            args = tuple(args)
        if keywords is None:
            keywords = {}
        elif type(keywords) is not dict:
            keywords = dict(keywords)
        # Its attributes are then the state's, and only those, put in its
        # own dictionary as CPython puts them: no property of its class,
        # `__dict__` among them, is asked to read, set or delete one.
        from _pickle import own_fields
        fields = own_fields(self)
        fields.clear()
        if given is not None:
            fields.update(given)
        fields['func'] = func
        fields['args'] = args
        fields['keywords'] = keywords


class partialmethod:

    def __init__(*given, **keywords):
        if len(given) < 2:
            raise TypeError("partialmethod.__init__() missing 1 required positional argument: 'func'")
        self, func, args = given[0], given[1], given[2:]
        self.func = func
        self.args = args
        self.keywords = keywords

    def __get__(self, instance, owner=None):
        if instance is None:
            return self
        return partial(self.func, instance, *self.args, **self.keywords)


_MISSING = object()


def reduce(function, iterable, initial=_MISSING):
    it = iter(iterable)
    if initial is _MISSING:
        try:
            value = next(it)
        except StopIteration:
            raise TypeError('reduce() of empty iterable with no initial value')
    else:
        value = initial
    for element in it:
        value = function(value, element)
    return value


class _CacheInfo:

    def __init__(self, hits, misses, maxsize, currsize):
        self.hits = hits
        self.misses = misses
        self.maxsize = maxsize
        self.currsize = currsize


class _Cached:

    def __init__(self, func, maxsize, typed):
        self.__wrapped__ = func
        self._func = func
        self._maxsize = maxsize
        self._typed = typed
        # Least recently used first: a dict keeps the order keys went in.
        self._cache = {}
        self._hits = 0
        self._misses = 0
        update_wrapper(self, func)

    def __call__(self, *args, **kwargs):
        key = args
        if kwargs:
            key = key + (_MISSING,) + tuple(sorted(kwargs.items()))
        if self._typed:
            key = key + tuple(type(a) for a in args)
        if key in self._cache:
            self._hits += 1
            value = self._cache[key]
            if self._maxsize is not None:
                # Most recently used last, so it is evicted last.
                del self._cache[key]
                self._cache[key] = value
            return value
        self._misses += 1
        value = self._func(*args, **kwargs)
        self._cache[key] = value
        if self._maxsize is not None:
            while len(self._cache) > self._maxsize:
                del self._cache[next(iter(self._cache))]
        return value

    def __get__(self, instance, owner=None):
        # A cached method, bound to the object it is read through.
        if instance is None:
            return self
        return partial(self, instance)

    def cache_clear(self):
        self._cache = {}
        self._hits = 0
        self._misses = 0

    def cache_info(self):
        return _CacheInfo(self._hits, self._misses, self._maxsize, len(self._cache))


def lru_cache(maxsize=128, typed=False):
    if callable(maxsize) and not isinstance(maxsize, int):
        return _Cached(maxsize, 128, False)

    def decorate(func):
        return _Cached(func, maxsize, typed)
    return decorate


def cache(func):
    return _Cached(func, None, False)


class cached_property:

    def __init__(self, func):
        self.func = func
        self.attrname = getattr(func, '__name__', None)
        self.__doc__ = getattr(func, '__doc__', None)

    def __set_name__(self, owner, name):
        self.attrname = name

    def __get__(self, instance, owner=None):
        if instance is None:
            return self
        value = self.func(instance)
        instance.__dict__[self.attrname] = value
        return value


def cmp_to_key(mycmp):
    class K:
        def __init__(self, obj):
            self.obj = obj

        def __lt__(self, other):
            return mycmp(self.obj, other.obj) < 0

        def __gt__(self, other):
            return mycmp(self.obj, other.obj) > 0

        def __eq__(self, other):
            return mycmp(self.obj, other.obj) == 0

        def __le__(self, other):
            return mycmp(self.obj, other.obj) <= 0

        def __ge__(self, other):
            return mycmp(self.obj, other.obj) >= 0
    return K


def total_ordering(cls):
    def has(name):
        return name in cls.__dict__ if hasattr(cls, '__dict__') else hasattr(cls, name)
    if has('__lt__'):
        if not has('__gt__'):
            cls.__gt__ = lambda self, other: other < self
        if not has('__le__'):
            cls.__le__ = lambda self, other: not other < self
        if not has('__ge__'):
            cls.__ge__ = lambda self, other: not self < other
    elif has('__gt__'):
        if not has('__lt__'):
            cls.__lt__ = lambda self, other: other > self
        if not has('__le__'):
            cls.__le__ = lambda self, other: not self > other
        if not has('__ge__'):
            cls.__ge__ = lambda self, other: not other > self
    return cls


class singledispatchmethod:

    def __init__(self, func):
        self.func = func
        self.registry = {}

    def register(self, cls, method=None):
        if method is None:
            def decorate(f):
                self.registry[cls] = f
                return f
            return decorate
        self.registry[cls] = method
        return method


def singledispatch(func):
    registry = {}

    def wrapper(*args, **kw):
        if args:
            for cls in type(args[0]).__mro__ if hasattr(type(args[0]), '__mro__') else ():
                if cls in registry:
                    return registry[cls](*args, **kw)
        return func(*args, **kw)

    def register(cls, f=None):
        if f is None:
            def decorate(g):
                registry[cls] = g
                return g
            return decorate
        registry[cls] = f
        return f
    wrapper.register = register
    wrapper.registry = registry
    return wrapper
