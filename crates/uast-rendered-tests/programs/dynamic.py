# Code that reads its own variables, and code made while it runs.
from evaluated.plain import twice, where

name = "module level"


def reads():
    local = 3
    names = sorted(locals())
    exec("made = local * 2", globals(), locals())
    return names, eval("local + 1"), eval("name")


print(reads())
exec("def later(n):\n    return n + offset\noffset = 100")
print(later(1), "later" in globals(), twice(21), where())
namespace = {}
exec("from shapes.polygons import Square\nside = Square(4).area()", namespace)
print(namespace["side"], sorted(k for k in namespace if not k.startswith("__")))
from os.path import *

print(basename("/a/b.txt"), join("a", "b"))
