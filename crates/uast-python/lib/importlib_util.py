"""importlib.util, as far as programs here use it: find_spec."""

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
