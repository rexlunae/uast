# An error nothing catches: where it came from is written as Python writes it.
import sys


def inner(values, at):
    return values[at]


def outer(values):
    return [inner(values, n) for n in (0, 1, 5)]


print("before")
if len(sys.argv) > 1:
    sys.exit(int(sys.argv[1]))
outer([1, 2])
print("never")
