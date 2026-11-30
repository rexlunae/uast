"""A module is a value of its own, as CPython's is: an object of
`types.ModuleType` whose `__dict__` is its namespace, which is a dict
(`globals()` among them). Its type, attributes, repr, `dir()`, messages,
module-level `__getattr__`, and what copies and pickles make of it."""
import argparse, copy, os, pickle, sys, types

def say(label, f):
    try:
        print(label, repr(f()))
    except Exception as e:
        print(label, type(e).__name__, e)

me = sys.modules[__name__]

# `os` puts `os.path` in `sys.modules` as it loads.
say("os.path registered", lambda: sys.modules["os.path"] is os.path)
import os.path

# What a module is.
say("type", lambda: (type(sys), type(sys) is types.ModuleType, type(me) is types.ModuleType, type(os.path).__name__))
say("isinstance", lambda: (isinstance(sys, types.ModuleType), isinstance(sys, dict), isinstance(vars(sys), types.ModuleType)))
say("class", lambda: (sys.__class__ is types.ModuleType, types.ModuleType.__name__, types.ModuleType.__module__, repr(types.ModuleType)))
say("no __module__", lambda: (getattr(sys, "__module__", None), hasattr(types.ModuleType("n"), "__module__")))
say("repr", lambda: (repr(sys), str(types.ModuleType("made")), "%s" % types.ModuleType("fmt")))
say("same module", lambda: (os.path is sys.modules["os.path"], me is sys.modules["__main__"], __import__("os") is os))
say("identity", lambda: (sys == sys, sys != os, hash(sys) == hash(sys), len({sys, sys, os})))

# Its dict, which `globals()` and a function's `__globals__` are.
def where():
    return globals()

say("dict", lambda: (type(vars(sys)).__name__, vars(sys) is sys.__dict__, me.__dict__ is globals(), where() is globals()))
say("function globals", lambda: (where.__globals__ is globals(), type(where.__globals__).__name__))
say("dict is a dict", lambda: (isinstance(globals(), dict), repr(vars(types.ModuleType("r")))))
say("dict methods", lambda: sorted(vars(types.ModuleType("k")).keys()))
say("dict unhashable", lambda: hash(globals()))
say("dict equal", lambda: (vars(types.ModuleType("e")) == {"__name__": "e", "__doc__": None, "__package__": None, "__loader__": None, "__spec__": None}, types.ModuleType("e") == vars(types.ModuleType("e"))))
say("dict copy", lambda: (type(copy.copy(vars(types.ModuleType("c")))).__name__, copy.deepcopy(vars(types.ModuleType("c")))["__name__"]))
say("dict pickle", lambda: pickle.loads(pickle.dumps(vars(types.ModuleType("p"))))["__name__"])
say("dict or", lambda: (vars(types.ModuleType("o")) | {"x": 1})["x"])
me.set_on_module = 1
globals()["set_in_dict"] = 2
say("kept in step", lambda: (set_on_module, me.set_in_dict, "set_on_module" in globals()))

# Its attributes.
m = types.ModuleType("made")
m.x = 1
say("attributes", lambda: (m.x, getattr(m, "x"), hasattr(m, "y"), vars(m)["x"]))
del m.x
say("deleted", lambda: hasattr(m, "x"))
say("missing", lambda: sys.nope)
say("missing made", lambda: m.nope)
say("missing delete", lambda: delattr(m, "nope"))
m.__name__ = 3
say("missing unnamed", lambda: m.nope)
say("dir", lambda: (dir(types.ModuleType("d")), "path" in dir(sys)))
parser = argparse.ArgumentParser()
parser.add_argument("--output")
say("dir parsed", lambda: "output" in dir(parser.parse_args(["--output", "o"])))
say("dir modules", lambda: ("keys" in dir(sys.modules), "sys" in dir(sys.modules)))
exec("y = 2\ndef g():\n    return y\n", m.__dict__)
say("exec into", lambda: (m.y, m.g()))

# A module's own `__getattr__` and `__dir__`.
lazy = types.ModuleType("lazy")
exec('''
def __getattr__(name):
    if name == "made":
        return "made lazily"
    raise AttributeError(f"module {__name__!r} has no attribute {name!r}")

def __dir__():
    return ["made", "b", "a"]
''', lazy.__dict__)
say("own getattr", lambda: (lazy.made, getattr(lazy, "made"), hasattr(lazy, "other"), getattr(lazy, "other", "default")))
say("own getattr refuses", lambda: lazy.other)
say("own dir", lambda: dir(lazy))
sys.modules["lazy"] = lazy
from lazy import made
say("from import", lambda: made)
say("from import refuses", lambda: exec("from lazy import other", {}))
filed = types.ModuleType("filed")
filed.__file__ = "/nowhere/filed.py"
sys.modules["filed"] = filed
say("from import names file", lambda: exec("from filed import other", {}))
try:
    from lazy import other
except ImportError as e:
    say("from import error", lambda: (e.name, e.path))
raising = types.ModuleType("raising")
exec('''
__all__ = ["answer"]
def __getattr__(name):
    if name == "answer":
        return 42
    if name == "boom":
        raise RuntimeError("boom")
    raise AttributeError(name)
''', raising.__dict__)
sys.modules["raising"] = raising
say("from import raises", lambda: exec("from raising import boom", {}))
from raising import *
say("star import", lambda: answer)
listed = types.ModuleType("listed")
listed.__all__ = ["absent"]
sys.modules["listed"] = listed
say("star import missing", lambda: exec("from listed import *", {}))

# What a module refuses.
for proto in range(6):
    say("pickle %d" % proto, lambda: pickle.dumps(sys, proto))
say("copy", lambda: copy.copy(sys))
say("deepcopy", lambda: copy.deepcopy([os]))
say("len", lambda: len(sys))
say("iterate", lambda: iter(sys))
say("subscript", lambda: sys["path"])
say("call", lambda: sys())
say("truth", lambda: bool(types.ModuleType("b")))
