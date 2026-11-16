import sys


def t(name, f):
    try:
        print(name, f())
    except Exception as e:
        print(name, 'RAISED', type(e).__name__, e)


# What sys.meta_path starts with.
print([getattr(f, '__name__', type(f).__name__) for f in sys.meta_path][-3:])
before = len(sys.meta_path)

import moved
print(len(sys.meta_path) - before, type(sys.meta_path[-1]).__name__)

# Members of the lazy module, and submodules only its finder knows.
from moved.moves import StringIO, reduce
print(StringIO.__name__, reduce(lambda a, b: a + b, [1, 2, 3]))
import moved.moves.shelf
print(moved.moves.shelf.join('a', 'b'), type(moved.moves.shelf).__name__)
from moved.moves.shelf import OrderedDict
print(OrderedDict.__name__, sorted(dir(moved.moves.shelf)))
import moved.moves.shelf_again as again
print(again is moved.moves.shelf, again.__name__)
from moved.moves import queue
print(queue.__name__, queue.put('x'), queue.put('y'))
import moved.moves.queue as q2
print(q2 is queue, q2 is sys.modules['queue_like'], 'moved.moves.queue' in sys.modules)
from moved.moves import textwrap
print(textwrap.dedent('  a\n  b'))
print(sorted(n for n in sys.modules if n.startswith('moved')))
print(moved.moves.__name__, moved.moves.__path__, moved.moves.__package__,
      moved.moves.__loader__ is moved._importer, moved.moves.__spec__.name)
import importlib
print(importlib.import_module('moved.moves.shelf') is moved.moves.shelf)

# What no finder has is still not found.
t('missing', lambda: __import__('moved.moves.nothing'))
t('missing from', lambda: importlib.import_module('moved.nothing'))
t('missing top', lambda: __import__('no_such_module_anywhere'))
try:
    from moved.moves import nothing_there
except ImportError as e:
    print('ImportError', type(e).__name__)


# A finder ahead of the standard ones is asked first; one with no
# find_spec is passed over; a module in sys.modules is not looked for.
class Module(object):
    def __init__(self, name, value):
        self.__name__ = name
        self.value = value


class Ahead(object):
    asked = []

    def find_spec(self, name, path, target=None):
        self.asked.append((name, path))
        if name in ('queue_like_two', 'made_up', 'failing', 'made_up.inner'):
            from importlib.util import spec_from_loader
            return spec_from_loader(name, self, is_package=(name == 'made_up'))
        return None

    def create_module(self, spec):
        if spec.name == 'made_up.inner':
            return Module(spec.name, 0)
        return None

    def exec_module(self, module):
        if module.__name__ == 'failing':
            raise ValueError('cannot run')
        module.value = 'from ' + type(self).__name__
        module.ran = getattr(module, 'ran', 0) + 1


class Old(object):
    def find_module(self, name, path=None):
        raise RuntimeError('an old finder is not asked')


class OldLoader(object):
    def find_spec(self, name, path, target=None):
        if name == 'old_style':
            from importlib.util import spec_from_loader
            return spec_from_loader(name, self)
        return None

    def load_module(self, name):
        module = Module(name, 'old')
        sys.modules[name] = module
        return module


sys.meta_path.insert(0, Ahead())
sys.meta_path.insert(0, Old())
sys.meta_path.append(OldLoader())
import made_up
import types
print(made_up.value, made_up.ran, made_up.__name__, made_up.__path__, made_up.__spec__.name,
      isinstance(made_up, types.ModuleType))
import made_up.inner
print(type(made_up.inner).__name__, made_up.inner.value, made_up.inner.__package__,
      sys.modules['made_up.inner'] is made_up.inner)
import made_up as again_made
print(again_made is made_up, made_up.ran)
t('failing', lambda: __import__('failing'))
print('failing' in sys.modules)
import old_style
print(old_style.value, type(old_style).__name__)
import json
print(json.dumps([1]), ('json', None) in Ahead.asked, ('made_up', None) in Ahead.asked,
      ('made_up.inner', []) in Ahead.asked, [n for n, _ in Ahead.asked].count('made_up'))
import queue_like
print(queue_like.loaded, ('queue_like', None) in Ahead.asked)
