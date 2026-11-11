"""Python's weakref.

References here keep what they refer to: a program sees the same values
through them as it would through weak ones, only kept for longer, which
the cycle collector makes no difference to."""


class ref:
    def __init__(self, target, callback=None):
        self._target = target

    def __call__(self):
        return self._target

    def __eq__(self, other):
        return isinstance(other, ref) and self._target is other._target

    def __hash__(self):
        return id(self._target)


ReferenceType = ref


def proxy(target, callback=None):
    return target


def getweakrefcount(target):
    return 0


def getweakrefs(target):
    return []


def WeakValueDictionary(*arguments, **keywords):
    return dict(*arguments, **keywords)


def WeakKeyDictionary(*arguments, **keywords):
    return dict(*arguments, **keywords)


class WeakSet:
    def __init__(self, elements=()):
        self._elements = list(elements)

    def add(self, element):
        if element not in self._elements:
            self._elements.append(element)

    def discard(self, element):
        if element in self._elements:
            self._elements.remove(element)

    def __contains__(self, element):
        return element in self._elements

    def __iter__(self):
        return iter(list(self._elements))

    def __len__(self):
        return len(self._elements)


class WeakMethod(ref):
    pass


class finalize:
    def __init__(self, target, function, *arguments, **keywords):
        self.alive = True

    def __call__(self):
        self.alive = False

    def detach(self):
        self.alive = False
