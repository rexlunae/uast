import types


class Raising:
    @property
    def __mro_entries__(self):
        raise ValueError('not now')


class Missing:
    @property
    def __mro_entries__(self):
        raise AttributeError('none here')


class Entries:
    def __mro_entries__(self, bases):
        return (dict,)


print(types.resolve_bases((Entries(), int)))
missing = Missing()
print(types.resolve_bases((missing, int)) == (missing, int))
try:
    types.resolve_bases((Raising(), int))
except ValueError as e:
    print('ValueError:', e)


class Numbered:
    def __dir__(self):
        return [3, 1, 2]


class Mixed:
    def __dir__(self):
        return ['b', 1]


class Tupled:
    def __dir__(self):
        return ('b', 'a')


print(dir(Numbered()), dir(Tupled()))
try:
    dir(Mixed())
except TypeError as e:
    print('TypeError:', e)
