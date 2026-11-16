import sys


class Declines:
    """A finder that has no module at all, and notes what it is asked."""

    def __init__(self):
        self.asked = []

    def find_spec(self, name, path, target=None):
        self.asked.append(name)
        return None


# Put first before anything else is imported: the modules the interpreter
# itself needs to ask a finder are found all the same.
finder = Declines()
sys.meta_path.insert(0, finder)
import os
import types
import importlib
import importlib.util
import json
import widget
print(os.sep, types.ModuleType.__name__, importlib.util.find_spec.__name__)
print(json.dumps([widget.origin]))
print([name for name in finder.asked if name in ('widget', 'nowhere')])
try:
    import nowhere
except ImportError as e:
    print(type(e).__name__, e)
print([name for name in finder.asked if name in ('widget', 'nowhere')])
