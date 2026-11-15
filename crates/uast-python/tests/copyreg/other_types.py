import collections, copy, copyreg, io, pickle, types


def t(name, f):
    try:
        print(name, f())
    except Exception as e:
        print(name, type(e).__name__, e)


def says(text):
    return lambda value: (str, (text,))


def both(value):
    return (pickle.loads(pickle.dumps(value)), copy.copy(value), copy.deepcopy(value))


class Meta(type):
    pass


class WithMeta(metaclass=Meta):
    pass


class Derived(WithMeta):
    pass


class Plain:
    pass


def function():
    pass


# The type registered is the value's real type: a class's metaclass, a
# builtin function's type. A class is still copied as itself.
copyreg.pickle(Meta, lambda c: (str, ('class ' + c.__name__,)))
print(both(WithMeta)[0], both(Derived)[0], both(WithMeta)[1] is WithMeta, both(WithMeta)[2] is WithMeta)
made = pickle.loads(pickle.dumps([WithMeta, Plain, WithMeta]))
print(made[0], made[1] is Plain, made[2])
del copyreg.dispatch_table[Meta]

copyreg.pickle(type(len), lambda f: (str, ('builtin ' + f.__name__,)))
made = pickle.loads(pickle.dumps([len, abs, function]))
print(made[:2], made[2] is function)
print(copy.copy(len) is len, copy.deepcopy(len) is len)
del copyreg.dispatch_table[type(len)]

# A function, and a class whose type is type, are globals whatever is
# registered for their types.
copyreg.pickle(types.FunctionType, says('a function'))
copyreg.pickle(type, says('a class'))
print(both(function) == (function,) * 3, both(Plain) == (Plain,) * 3)
del copyreg.dispatch_table[types.FunctionType]
del copyreg.dispatch_table[type]

# The builtin types a pickle has its own opcodes for are written with
# them; copy and deepcopy each have their own list of the types they copy
# themselves.
for kind, value in ((int, 3), (float, 1.5), (bool, True), (str, 's'), (bytes, b'b'), (type(None), None),
                    (tuple, (1, [2])), (list, [1, [2]]), (dict, {1: [2]}), (set, {1, 2}),
                    (frozenset, frozenset({1, 2})), (bytearray, bytearray(b'ba')),
                    (slice, slice(1, 2))):
    copyreg.pickle(kind, says('registered ' + kind.__name__))
    print(kind.__name__, both(value))
    del copyreg.dispatch_table[kind]


# Classes deriving from builtin types are asked about, deepcopy included,
# after a __deepcopy__ of their own.
class Number(int):
    pass


class Text(str):
    def __deepcopy__(self, memo):
        return 'own deepcopy'


class Items(list):
    pass


copyreg.pickle(Number, says('a Number'))
copyreg.pickle(Text, says('a Text'))
copyreg.pickle(Items, says('an Items'))
print(both(Number(3)), both(Text('t')), both(Items([1])))
print(copy.deepcopy([Number(3), Number(4)]), copy.deepcopy({'k': Items()}))
for kind in (Number, Text, Items):
    del copyreg.dispatch_table[kind]
print(both(Number(3)), both(Items([1])), type(copy.deepcopy(Number(3))).__name__)


# A pickler's own table is indexed: any mapping will do, and a KeyError
# says nothing is registered there. copyreg's table is then not asked.
class Table:
    def __init__(self, entries):
        self.entries = entries

    def __getitem__(self, kind):
        print('asked for', kind.__name__)
        return self.entries[kind]


class Lookup(collections.UserDict):
    def __missing__(self, kind):
        raise KeyError(kind)


class Broken:
    def __getitem__(self, kind):
        raise ValueError('a broken table')


class Thing:
    def __init__(self, n):
        self.n = n


def dumped(table, value, proto=4):
    out = io.BytesIO()
    pickler = pickle.Pickler(out, proto)
    pickler.dispatch_table = table
    pickler.dump(value)
    return pickle.loads(out.getvalue())


copyreg.pickle(Thing, says('from copyreg'))
print(dumped(Table({Thing: says('from the table')}), [Thing(1), Plain(), 5, Thing(2)])[::3])
print(dumped(Table({}), Thing(1)).n)
print(dumped(Lookup({Thing: says('from a UserDict')}), Thing(1)), dumped(Lookup(), Thing(1)).n)
t('broken', lambda: dumped(Broken(), Thing(1)))
t('no table', lambda: dumped(None, Thing(1)))
print(pickle.loads(pickle.dumps(Thing(1))))
del copyreg.dispatch_table[Thing]

# Values copy and deepcopy give back or make again themselves.
values = (len, function, Plain, WithMeta, slice(1, [2]), bytearray(b'ba'), frozenset({1}), (1, [2]))
for value in values:
    made = (copy.copy(value), copy.deepcopy(value))
    print(type(value).__name__, made[0] is value, made[1] is value, type(made[1]) is type(value), repr(made[1]) == repr(value))
print(copy.deepcopy(slice(1, [2])).stop, type(copy.copy(bytearray(b'ba'))).__name__)

# A memo given to deepcopy is asked first, about any value.
text, pair = 'text', (1, 2)
memo = {id(Plain): 'a class', id(len): 'len', id(function): 'a function', id(text): 'a str', id(pair): 'a tuple',
        id(None): 'none'}
print(copy.deepcopy([Plain, len, function, text, pair, None, WithMeta, abs], memo)[:6])
print(copy.deepcopy({'k': [Plain, text]}, memo), copy.deepcopy(text, memo), copy.deepcopy(text))
