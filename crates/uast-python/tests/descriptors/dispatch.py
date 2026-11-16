# A dict subclass that is also a descriptor, binding the functions it
# holds to the object it is read through (html5lib's MethodDispatcher).
from collections.abc import Mapping


class Dispatcher(dict):
    def __init__(self, items=()):
        entries = []
        for name, value in items:
            if isinstance(name, (list, tuple, frozenset, set)):
                for item in name:
                    entries.append((item, value))
            else:
                entries.append((name, value))
        dict.__init__(self, entries)
        assert len(self) == len(entries)
        self.default = None

    def __getitem__(self, key):
        return dict.get(self, key, self.default)

    def __get__(self, instance, owner=None):
        return Bound(instance, self)


class Bound(Mapping):
    def __init__(self, instance, dispatcher):
        self.instance = instance
        self.dispatcher = dispatcher

    def __getitem__(self, key):
        return self.dispatcher[key].__get__(self.instance)

    def get(self, key, default):
        if key in self.dispatcher:
            return self[key]
        return default

    def __iter__(self):
        return iter(self.dispatcher)

    def __len__(self):
        return len(self.dispatcher)

    def __contains__(self, key):
        return key in self.dispatcher


class Phase:
    def __init__(self, name):
        self.name = name

    def start_a(self, token):
        return 'a:%s:%s' % (self.name, token)

    def start_other(self, token):
        return 'other:%s:%s' % (self.name, token)

    handlers = Dispatcher([
        ('a', start_a),
        (('b', 'c'), start_other),
    ])
    handlers.default = start_other


p = Phase('body')
print(type(p.handlers).__name__, len(p.handlers), sorted(p.handlers))
print(p.handlers['a']('t1'), p.handlers['c']('t2'), p.handlers['zzz']('t3'))
print(p.handlers.get('a', None)('t4'), p.handlers.get('nope', 'dflt'))
print('a' in p.handlers, 'q' in p.handlers, list(p.handlers.keys()))
print(isinstance(p.handlers, Mapping), type(Phase.__dict__['handlers']).__name__)

# A function's __get__ itself: through an object, through nothing.
f = Phase.start_a
bound = f.__get__(p)
print(bound('t5'), bound.__self__ is p, bound.__func__ is f)
print(f.__get__(None, Phase) is f, f.__get__(None, object) is f, f.__get__(p, Phase)('t6'))
for call in (lambda: f.__get__(instance=p), lambda: f.__get__(), lambda: f.__get__(None),
             lambda: f.__get__(None, None), lambda: f.__get__(p, Phase, 3)):
    try:
        call()
    except TypeError as e:
        print('TypeError', e)
