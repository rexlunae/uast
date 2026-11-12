"""importlib.util, as far as programs here use it: find_spec, spec_from_loader
and module_from_spec."""

import importlib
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


def spec_from_loader(name, loader, *, origin=None, is_package=None):
    if origin is None and hasattr(loader, "get_filename"):
        try:
            origin = loader.get_filename(name)
        except ImportError:
            origin = None
    if is_package is None and hasattr(loader, "is_package"):
        try:
            is_package = loader.is_package(name)
        except ImportError:
            is_package = None
    spec = ModuleSpec(name, loader, origin=origin, is_package=is_package)
    spec.has_location = origin is not None
    return spec


def module_from_spec(spec):
    """A new module for `spec`, its code not yet run (exec_module runs it)."""
    module = None
    if spec.loader is not None and hasattr(spec.loader, "create_module"):
        module = spec.loader.create_module(spec)
    if module is None:
        module = types.ModuleType(spec.name)
    module.__spec__ = spec
    module.__loader__ = spec.loader
    module.__package__ = spec.parent
    if spec.submodule_search_locations is not None:
        module.__path__ = spec.submodule_search_locations
    if spec.has_location and spec.origin is not None:
        module.__file__ = spec.origin
    return module
