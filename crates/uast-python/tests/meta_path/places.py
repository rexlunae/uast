import sys
import types
from importlib.machinery import ModuleSpec

standard = list(sys.meta_path)[-3:]
names = [finder.__name__ for finder in standard]
print(names)


class Finder:
    """Finds the modules named in `serves`, and says when it is asked."""

    def __init__(self, label, serves, fails=0):
        self.label = label
        self.serves = serves
        self.fails = fails
        self.asked = []

    def find_spec(self, name, path, target=None):
        self.asked.append(name)
        if name in self.serves:
            return ModuleSpec(name, self)
        return None

    def create_module(self, spec):
        return None

    def exec_module(self, module):
        print(self.label, 'runs', module.__name__)
        module.origin = self.label
        if self.fails:
            self.fails -= 1
            # The module can be imported while it runs, and what was
            # imported then is not kept when the run fails.
            again = __import__(module.__name__)
            print('itself while running:', again is module)
            raise RuntimeError('no ' + module.__name__ + ' yet')


def forget(*modules):
    for name in modules:
        sys.modules.pop(name, None)


def place(finder, before):
    """Puts `finder` just ahead of the standard finder named `before`,
    or at the end."""
    at = len(sys.meta_path)
    for index, other in enumerate(sys.meta_path):
        if before is not None and getattr(other, '__name__', None) == before:
            at = index
    sys.meta_path.insert(at, finder)


def origin_of(name):
    try:
        module = __import__(name)
    except ImportError as e:
        return type(e).__name__
    return getattr(module, 'origin', 'the interpreter')


# A finder is asked exactly where it stands among the standard three.
for before in ['BuiltinImporter', 'FrozenImporter', 'PathFinder', None]:
    finder = Finder('finder before %s' % before, ['binascii', 'ntpath', 'widget', 'nowhere'])
    place(finder, before)
    for name in ['binascii', 'ntpath', 'widget', 'nowhere']:
        forget(name)
        print(before, name, '->', origin_of(name))
    print(before, 'asked for', [n for n in finder.asked if n in finder.serves])
    sys.meta_path.remove(finder)
    forget('binascii', 'ntpath', 'widget', 'nowhere')

# With none of the standard finders, only the program's are asked.
kept = list(sys.meta_path)
only = Finder('the only finder', ['nowhere'])
sys.meta_path[:] = [only]
print(origin_of('widget'), origin_of('nowhere'))
sys.meta_path[:] = kept
forget('widget', 'nowhere')

# A list bound to the name anew is the one that is walked.
first = Finder('a finder in a new list', ['widget'])
sys.meta_path = [first] + kept
print(origin_of('widget'))
sys.meta_path = kept
forget('widget')
print(origin_of('widget'))
forget('widget')

# A load that fails leaves nothing behind: the next import runs it again.
failing = Finder('a finder that fails once', ['fragile'], fails=1)
sys.meta_path.insert(0, failing)
try:
    import fragile
except RuntimeError as e:
    print('RuntimeError:', e, '| kept:', 'fragile' in sys.modules)
import fragile
print(fragile.origin, 'fragile' in sys.modules)
sys.meta_path.remove(failing)

# sys.modules is where an import looks first.
import widget
widget.origin = 'changed'
del sys.modules['widget']
import widget
print(widget.origin)
other = types.ModuleType('widget')
other.origin = 'put there by the program'
sys.modules['widget'] = other
import widget
print(widget.origin, widget is other)
sys.modules.pop('widget')
import widget as again
print(again.origin, again is other)
