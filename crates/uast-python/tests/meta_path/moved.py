"""A module that serves lazily made submodules through a finder of its
own in sys.meta_path, the way compatibility libraries do."""

import sys
import types
from importlib.util import spec_from_loader


class _LazyDescr(object):

    def __init__(self, name):
        self.name = name

    def __get__(self, obj, tp):
        result = self._resolve()
        setattr(obj, self.name, result)
        try:
            # The class keeps the descriptor no longer.
            delattr(obj.__class__, self.name)
        except AttributeError:
            pass
        return result


class MovedModule(_LazyDescr):

    def __init__(self, name, real):
        super(MovedModule, self).__init__(name)
        self.mod = real

    def _resolve(self):
        __import__(self.mod)
        return sys.modules[self.mod]


class MovedAttribute(_LazyDescr):

    def __init__(self, name, real_module, real_name):
        super(MovedAttribute, self).__init__(name)
        self.mod = real_module
        self.attr = real_name

    def _resolve(self):
        __import__(self.mod)
        return getattr(sys.modules[self.mod], self.attr)


class _LazyModule(types.ModuleType):

    def __init__(self, name):
        super(_LazyModule, self).__init__(name)
        self.__doc__ = self.__class__.__doc__

    def __dir__(self):
        attrs = ["__doc__", "__name__"]
        attrs += [attr.name for attr in self._moved_attributes]
        return attrs

    _moved_attributes = []


class _MovedImporter(object):

    """A meta path importer for the modules this one serves."""

    def __init__(self, module_name):
        self.name = module_name
        self.known_modules = {}

    def _add_module(self, mod, *fullnames):
        for fullname in fullnames:
            self.known_modules[self.name + "." + fullname] = mod

    def _get_module(self, fullname):
        return self.known_modules[self.name + "." + fullname]

    def find_spec(self, fullname, path, target=None):
        if fullname in self.known_modules:
            return spec_from_loader(fullname, self)
        return None

    def __get_module(self, fullname):
        try:
            return self.known_modules[fullname]
        except KeyError:
            raise ImportError("This loader does not know module " + fullname)

    def load_module(self, fullname):
        try:
            return sys.modules[fullname]
        except KeyError:
            pass
        mod = self.__get_module(fullname)
        if isinstance(mod, MovedModule):
            mod = mod._resolve()
        else:
            mod.__loader__ = self
        sys.modules[fullname] = mod
        return mod

    def is_package(self, fullname):
        return hasattr(self.__get_module(fullname), "__path__")

    def get_code(self, fullname):
        self.__get_module(fullname)
        return None
    get_source = get_code

    def create_module(self, spec):
        return self.load_module(spec.name)

    def exec_module(self, module):
        pass


_importer = _MovedImporter(__name__)


class _MovedItems(_LazyModule):

    """Lazy loading of moved objects"""
    __path__ = []  # mark as package


_moved_attributes = [
    MovedAttribute("StringIO", "io", "StringIO"),
    MovedAttribute("reduce", "functools", "reduce"),
    MovedModule("queue", "queue_like"),
    MovedModule("textwrap", "textwrap"),
]
for attr in _moved_attributes:
    setattr(_MovedItems, attr.name, attr)
    if isinstance(attr, MovedModule):
        _importer._add_module(attr, "moves." + attr.name)
del attr

_MovedItems._moved_attributes = _moved_attributes

moves = _MovedItems(__name__ + ".moves")
_importer._add_module(moves, "moves")


class Module_shelf(_LazyModule):

    """Lazy loading of moved objects in moved.moves.shelf"""


_shelf_attributes = [
    MovedAttribute("join", "os.path", "join"),
    MovedAttribute("OrderedDict", "collections", "OrderedDict"),
]
for attr in _shelf_attributes:
    setattr(Module_shelf, attr.name, attr)
del attr

Module_shelf._moved_attributes = _shelf_attributes

_importer._add_module(Module_shelf(__name__ + ".moves.shelf"),
                      "moves.shelf", "moves.shelf_again")

# Turn this module into a package.
__path__ = []
__package__ = __name__
if globals().get("__spec__") is not None:
    __spec__.submodule_search_locations = []
# Remove another copy's importer, as when this module is loaded again.
if sys.meta_path:
    for i, importer in enumerate(sys.meta_path):
        if (type(importer).__name__ == "_MovedImporter" and
                importer.name == __name__):
            del sys.meta_path[i]
            break
    del i, importer
sys.meta_path.append(_importer)
