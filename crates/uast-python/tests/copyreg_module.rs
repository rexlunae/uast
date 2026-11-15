//! `copyreg`: reduction functions registered by type, and extension codes.

mod common;
use common::run;

/// `copyreg` holds what CPython's holds, `pickle` and `copy` ask its
/// `dispatch_table` (or the pickler's own) before an object's own hooks,
/// and registered extension codes are written and read as CPython does.
/// The expected output is what CPython 3.13 prints for the same program.
#[test]
fn copyreg_registers_as_cpython_does() {
    let out = run(include_str!("copyreg/registry.py"));
    let expected = include_str!("copyreg/registry.out");
    for (line, (ours, cpython)) in out.lines().zip(expected.lines()).enumerate() {
        assert_eq!(ours, cpython, "line {}", line + 1);
    }
    assert_eq!(out.lines().count(), expected.lines().count());
}

/// The type asked about is the value's real type (a class's metaclass, the
/// type of builtin functions), the builtin types pickle, copy and deepcopy
/// handle themselves are each CPython's own, classes deriving from builtin
/// types are asked about after their own `__deepcopy__`, and a pickler's
/// own table is indexed, a KeyError saying nothing is registered. The
/// expected output is what CPython 3.13 prints for the same program.
#[test]
fn copyreg_is_asked_about_the_types_cpython_asks_about() {
    let out = run(include_str!("copyreg/other_types.py"));
    let expected = include_str!("copyreg/other_types.out");
    for (line, (ours, cpython)) in out.lines().zip(expected.lines()).enumerate() {
        assert_eq!(ours, cpython, "line {}", line + 1);
    }
    assert_eq!(out.lines().count(), expected.lines().count());
}

/// How a YAML library's representer uses the module when it is imported
/// and when it meets an object: Chromium's policy templates step failed on
/// the import alone.
#[test]
fn a_representer_looks_a_class_up_in_the_dispatch_table() {
    let out = run(r##"
import datetime, copyreg, types, base64, collections

class Representer:
    representers = {}
    @classmethod
    def add(cls, kind, representer):
        if 'representers' not in cls.__dict__:
            cls.representers = cls.representers.copy()
        cls.representers[kind] = representer
    def represent_object(self, data):
        cls = type(data)
        if cls in copyreg.dispatch_table:
            reduce = copyreg.dispatch_table[cls](data)
        elif hasattr(data, '__reduce_ex__'):
            reduce = data.__reduce_ex__(2)
        else:
            return 'cannot represent an object'
        reduce = (list(reduce) + [None] * 5)[:5]
        function, args, state, listitems, dictitems = reduce
        if function.__name__ == '__newobj__':
            function = args[0]
            args = args[1:]
        return (function.__name__, list(args), state)

for kind in (complex, tuple, type, collections.OrderedDict, types.FunctionType,
             types.BuiltinFunctionType, types.ModuleType, object):
    Representer.add(kind, Representer.represent_object)
print(len(Representer.representers))

class Point:
    def __init__(self, x, y): self.x, self.y = x, y
    def __reduce_ex__(self, protocol):
        return (copyreg.__newobj__, (Point,), {'x': self.x, 'y': self.y})

class Registered:
    def __init__(self, n): self.n = n

copyreg.pickle(Registered, lambda r: (Registered, (r.n,)))
r = Representer()
print(r.represent_object(Point(1, 2)))
print(r.represent_object(Registered(3)))
"##);
    assert_eq!(
        out,
        "8\n('Point', [], {'x': 1, 'y': 2})\n('Registered', [3], None)\n"
    );
}
