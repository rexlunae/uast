"""The finders a program puts in sys.meta_path, asked for a module in
their place in it, as CPython's import system asks them.

sys.meta_path starts with CPython's own three finders. They stand for the
interpreter's own search, which runs between the finders ahead of the
first of them and the others: find_first asks those ahead, find_last the
rest."""

import sys
from _frozen_importlib import BuiltinImporter, FrozenImporter, PathFinder

_STANDARD = (BuiltinImporter, FrozenImporter, PathFinder)


def _standard(finder):
    for standard in _STANDARD:
        if finder is standard:
            return True
    return False


def _finders(ahead):
    """The program's finders ahead of the first standard one, or the
    others."""
    found = []
    passed = False
    for finder in list(sys.meta_path):
        if _standard(finder):
            passed = True
        elif passed != ahead:
            found.append(finder)
    return found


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


def _found(name, finders):
    searched, path = _search_path(name)
    if not searched:
        return None
    for finder in finders:
        # A finder with no find_spec is passed over, as CPython 3.12 and
        # later pass over it.
        find_spec = getattr(finder, 'find_spec', None)
        if find_spec is None:
            continue
        spec = find_spec(name, path)
        if spec is not None:
            return _loaded(spec)
    return None


def _loaded(spec):
    """The module of `spec`, made and run by its loader, as CPython's
    _load_unlocked does it."""
    from importlib.util import module_from_spec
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


def find_first(name):
    return _found(name, _finders(True))


def find_last(name):
    return _found(name, _finders(False))
