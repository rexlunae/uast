"""importlib.util, as far as programs here use it: find_spec,
spec_from_file_location, spec_from_loader and module_from_spec."""

import importlib
import os
import types


def resolve_name(name, package):
    if not name.startswith("."):
        return name
    dots = len(name) - len(name.lstrip("."))
    base = package.rsplit(".", dots - 1)[0]
    rest = name[dots:]
    return base + "." + rest if rest else base


def find_spec(name, package=None):
    """The spec of the module `name`, found by importing it, or None when
    there is none."""
    name = resolve_name(name, package)
    try:
        module = importlib.import_module(name)
    except ImportError:
        return None
    return types.SimpleNamespace(
        name=name,
        origin=getattr(module, "__file__", None),
        loader=None,
        parent=name.rpartition(".")[0],
        submodule_search_locations=getattr(module, "__path__", None),
        has_location=hasattr(module, "__file__"),
    )


class ModuleSpec:
    """What a module is made from: its name, loader and where it is."""

    def __init__(self, name, loader, *, origin=None, loader_state=None,
                 is_package=None):
        self.name = name
        self.loader = loader
        self.origin = origin
        self.loader_state = loader_state
        self.submodule_search_locations = [] if is_package else None
        self.cached = None
        self.has_location = False

    @property
    def parent(self):
        if self.submodule_search_locations is None:
            return self.name.rpartition(".")[0]
        return self.name

    def __repr__(self):
        return "ModuleSpec(name=%r, loader=%r, origin=%r)" % (
            self.name, self.loader, self.origin)


_POPULATE = object()


def spec_from_file_location(name, location=None, *, loader=None,
                            submodule_search_locations=_POPULATE):
    """A spec for a module at a file, as CPython's: its location is its
    origin and its __file__, and a package searches its directory."""
    if location is None:
        location = "<unknown>"
        if hasattr(loader, "get_filename"):
            try:
                location = loader.get_filename(name)
            except ImportError:
                pass
    else:
        # Absolute as CPython's _path_abspath makes it: under the working
        # directory, with no component collapsed (a link may precede a ..).
        location = os.fspath(location)
        if not os.path.isabs(location):
            location = os.path.join(os.getcwd(), location.removeprefix("./"))
    spec = ModuleSpec(name, loader, origin=location)
    spec.has_location = True
    if loader is None:
        # The loader for the file's suffix; a file no loader reads has no
        # spec.
        from importlib.machinery import SOURCE_SUFFIXES, SourceFileLoader
        if not location.endswith(tuple(SOURCE_SUFFIXES)):
            return None
        loader = spec.loader = SourceFileLoader(name, location)
    if submodule_search_locations is _POPULATE:
        if hasattr(loader, "is_package"):
            try:
                is_package = loader.is_package(name)
            except ImportError:
                pass
            else:
                if is_package:
                    spec.submodule_search_locations = []
    else:
        spec.submodule_search_locations = submodule_search_locations
    if spec.submodule_search_locations == [] and location:
        spec.submodule_search_locations.append(os.path.split(location)[0])
    return spec


def spec_from_loader(name, loader, *, origin=None, is_package=None):
    """A spec for a module made by `loader`, as CPython's: one whose loader
    names a file is made as spec_from_file_location makes it; any other
    keeps its origin only as a description, with no __file__."""
    if origin is None:
        origin = getattr(loader, "_ORIGIN", None)
    if not origin and hasattr(loader, "get_filename"):
        if is_package is None:
            return spec_from_file_location(name, loader=loader)
        search = [] if is_package else None
        return spec_from_file_location(name, loader=loader,
                                       submodule_search_locations=search)
    if is_package is None:
        if hasattr(loader, "is_package"):
            try:
                is_package = loader.is_package(name)
            except ImportError:
                is_package = None
        else:
            is_package = False
    return ModuleSpec(name, loader, origin=origin, is_package=is_package)


class NamespaceLoader:
    """The loader of a namespace package: a package with no code of its
    own, only the directories its modules are searched in."""

    def __init__(self, name, path, path_finder):
        self._path = path

    def is_package(self, fullname):
        return True

    def get_source(self, fullname):
        return ''

    def get_code(self, fullname):
        return compile('', '<string>', 'exec', dont_inherit=True)

    def create_module(self, spec):
        return None

    def exec_module(self, module):
        pass


def module_from_spec(spec):
    """A new module for `spec`, its code not yet run (exec_module runs it).
    A module the loader made keeps what it already has of its name, loader,
    package, path and file, as in CPython."""
    module = None
    if hasattr(spec.loader, "create_module"):
        module = spec.loader.create_module(spec)
    elif hasattr(spec.loader, "exec_module"):
        raise ImportError("loaders that define exec_module() must also define "
                          "create_module()")
    if module is None:
        module = types.ModuleType(spec.name)
    _set_missing(module, "__name__", spec.name)
    if spec.loader is None and spec.submodule_search_locations is not None:
        # A package with no loader is a namespace package: it is given
        # the loader of one, and a __file__ of None.
        loader = NamespaceLoader.__new__(NamespaceLoader)
        loader._path = spec.submodule_search_locations
        spec.loader = loader
        module.__file__ = None
    _set_missing(module, "__loader__", spec.loader)
    _set_missing(module, "__package__", spec.parent)
    try:
        module.__spec__ = spec
    except AttributeError:
        pass
    if spec.submodule_search_locations is not None:
        _set_missing(module, "__path__", spec.submodule_search_locations)
    if spec.has_location:
        _set_missing(module, "__file__", spec.origin)
        # No bytecode is written here, so a module has no cache file
        # unless its spec names one.
        if spec.cached is not None:
            _set_missing(module, "__cached__", spec.cached)
    return module


def _set_missing(module, name, value):
    """Sets an attribute a module does not have yet (or has as None); one
    that cannot be set is left."""
    if getattr(module, name, None) is None:
        try:
            setattr(module, name, value)
        except AttributeError:
            pass
