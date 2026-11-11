"""Python's marshal, for the plain values it can hold.

Code objects are not values here, so what this writes is pickle's
format under marshal's names: it reads back what it wrote, which is all
callers such as caches need."""

import pickle

version = 4


def dumps(value, version=version):
    return pickle.dumps(value)


def loads(data):
    return pickle.loads(data)


def dump(value, file, version=version):
    file.write(dumps(value))


def load(file):
    return loads(file.read())
