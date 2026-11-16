"""A finder a program puts in sys.meta_path, asked for a module as
CPython's import system asks it.

sys.meta_path starts with CPython's own three finders. They stand for the
interpreter's own search; the interpreter walks the list, looks itself at
those, and calls find_with for each of the program's in its place."""

import sys
from importlib.util import module_from_spec


def _search_path(name):
    """Where a package's finders look for the module `name` in it: the
    package's __path__, and None for a module in no package. A module
    whose parent is no package is found by no finder."""
    parent = name.rpartition('.')[0]
    if not parent:
        return True, None
    package = sys.modules.get(parent)
    path = getattr(package, '__path__', None)
    return path is not None, path


def find_with(name, finder):
    """The module `name` as `finder` finds it, loaded, or None when it
    has none of that name."""
    if name in sys.modules:
        # Imported since the search for it began (by what this module
        # itself needed): it is the module, and no finder is asked.
        return sys.modules[name]
    searched, path = _search_path(name)
    if not searched:
        return None
    # A finder with no find_spec is passed over, as CPython 3.12 and
    # later pass over it.
    find_spec = getattr(finder, 'find_spec', None)
    if find_spec is None:
        return None
    spec = find_spec(name, path)
    if spec is None:
        return None
    return _loaded(spec)


def _loaded(spec):
    """The module of `spec`, made and run by its loader, as CPython's
    _load_unlocked does it."""
    name = spec.name
    loader = spec.loader
    if loader is not None and not hasattr(loader, 'exec_module'):
        # A loader of the old kind makes and runs the module itself.
        module = loader.load_module(name)
        if name not in sys.modules:
            sys.modules[name] = module
        return sys.modules[name]
    module = module_from_spec(spec)
    sys.modules[name] = module
    try:
        if loader is None:
            if spec.submodule_search_locations is None:
                raise ImportError('missing loader', name=name)
        else:
            loader.exec_module(module)
    except BaseException:
        sys.modules.pop(name, None)
        raise
    # The loader may have put another object there under the name.
    return sys.modules[name]
