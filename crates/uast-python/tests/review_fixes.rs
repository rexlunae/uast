//! Cases from review of the mojom work: exec and eval scopes, lazy
//! groupby, StopIteration in generators, zlib's checks, subcommands after
//! optional positionals, generator expressions' first iterable,
//! __getattr__ fallback, slice bounds, a namespace as its own key, dir()
//! with nothing given, and zip archives made, read and extracted safely.

mod common;
use common::{
    freed_after_discard, module_value_freed_after_discard, run, run_with, sys_kept_after_drop,
    watched_after,
};

#[test]
fn cases_from_review() {
    let out = run(r##"
import argparse, itertools, os, sys, zipfile, zlib

# exec and eval without globals use the module they run in; with globals,
# what was set before an error is kept.
exec("x = 5")
print(x, eval("x + 1"))
def f():
    y = 2
    exec("z = y + 1")
    return eval("y * 10")
print(f())
g = {}
try:
    exec("a = 1\nraise ValueError('v')", g)
except ValueError:
    print(g['a'])

# groupby reads lazily.
k, group = next(itertools.groupby(itertools.count(), key=lambda _: 0))
print(k, next(group), next(group))
groups = itertools.groupby('aabb')
first = next(groups)
second = next(groups)
print(first[0], list(first[1]), second[0], list(second[1]))

# A StopIteration a generator body raises is an error.
def broken():
    raise StopIteration('broken')
    yield 1
try:
    list(broken())
except RuntimeError as e:
    print('RuntimeError', e)

# zlib checks what wraps the data.
c = zlib.compress(b'abc')
for bad in (c[:-1] + bytes([c[-1] ^ 1]), c[:-2], b'\x00\x00' + c[2:]):
    try:
        zlib.decompress(bad)
    except zlib.error as e:
        print(str(e)[:8])
print(zlib.decompress(zlib.compress(b'gz', 6, 31), 47))

# A subcommand after a positional that may be empty.
p = argparse.ArgumentParser()
p.add_argument('maybe', nargs='?')
p.add_subparsers(dest='cmd').add_parser('run')
args = p.parse_args(['run'])
print(args.maybe, args.cmd)

# The first iterable of a generator expression is read where it is made.
def source():
    print('source')
    return [1, 2]
made = (n for n in source())
print('made', list(made))

# __getattr__ after __getattribute__ finds nothing.
class C:
    def __getattribute__(self, name):
        if name == 'alias':
            raise AttributeError(name)
        return object.__getattribute__(self, name)
    def __getattr__(self, name):
        if name == 'alias':
            return 42
        raise AttributeError(name)
print(C().alias, hasattr(C(), 'nope'))

# slice.indices takes integers or None.
try:
    slice('x', 3).indices(5)
except TypeError:
    print('TypeError')

# A module's namespace as its own key, kept as the namespace changes.
d = sys.__dict__
d[sys] = 'self'
for n in range(100):
    d['tmp%d' % n] = n
for n in range(100):
    del d['tmp%d' % n]
print(d[sys])
del d[sys]

# dir() with nothing given.
def names(a):
    b = 2
    return dir()
print(names(0))

# A zip archive made with 'x' is new; an empty file is not one; extracting
# keeps members inside the folder.
with zipfile.ZipFile('made.zip', 'w') as z:
    z.writestr('../outside.txt', 'no')
    z.writestr('inside/ok.txt', 'yes')
try:
    zipfile.ZipFile('made.zip', 'x')
except FileExistsError:
    print('exists')
open('empty.zip', 'wb').close()
try:
    zipfile.ZipFile('empty.zip')
except zipfile.BadZipFile:
    print('bad zip')
os.makedirs('out', exist_ok=True)
with zipfile.ZipFile('made.zip') as z:
    z.extractall('out')
print(os.path.exists('outside.txt'), sorted(os.listdir('out')))
"##);
    assert_eq!(
        out,
        r##"5 6
20
1
0 0 1
a [] b ['b', 'b']
RuntimeError generator raised StopIteration
Error -3
Error -5
Error -3
b'gz'
None run
source
made [1, 2]
42 False
TypeError
self
['a', 'b']
exists
bad zip
False ['inside', 'outside.txt']
"##
    );
}

#[test]
fn cases_from_the_second_review() {
    let files = [
        ("/work/modpkg/__init__.py", ""),
        ("/work/modpkg/glob.py", "def read():\n    return x\n"),
        ("/work/modpkg/child.py", "value = 7\n"),
    ];
    let out = run_with(
        r##"import sys, zipfile, types

# Objects that hash alike but are not equal are different keys.
class K:
    def __init__(self, n):
        self.n = n
    def __hash__(self):
        return 1
    def __eq__(self, other):
        return isinstance(other, K) and self.n == other.n
d = {K(1): 'first', K(2): 'second'}
print(len(d), d[K(1)], d[K(2)], len({K(1), K(1), K(3)}))
print((K(1),) in {(K(1),): 1}, (K(2),) in {(K(1),): 1})

# Sequence membership does not hash.
class BadHash:
    def __hash__(self):
        raise ValueError('bad')
b = BadHash()
print(b in [b], b in (b,))

# A module's namespace changed through its __dict__ is what its functions see.
import modpkg.glob as g
g.__dict__.update({'x': 1})
g.__dict__['x'] = 2
print(g.read())
del g.__dict__['x']
try:
    g.read()
except NameError:
    print('NameError')

# Packages in an archive find their children.
with zipfile.ZipFile('t.zip', 'w') as z:
    z.writestr('pkg/__init__.py', 'name = "pkg"\n')
    z.writestr('pkg/child.py', 'name = "child"\n')
root = types.ModuleType('root')
root.__path__ = ['t.zip']
sys.modules['root'] = root
import root.pkg.child
print(root.pkg.name, root.pkg.child.name)

# __import__ of a dotted name binds each child to its parent.
top = __import__('modpkg.child')
print(top.child.value)

# Only a dict's keys take any iterable in set operators.
try:
    {1} | [2]
except TypeError:
    print('TypeError')
print(sorted({'a': 1, 'b': 2}.keys() | ['c']), sorted({'a', 'b'} - {'b': 1}.keys()))
print({'a': 1}.keys(), type({}.keys()).__name__, isinstance({}.keys(), set))

# Private annotations are named as the members they become.
class C:
    __x: int = 1
print(hasattr(C, '_C__x'), list(C.__annotations__))
"##,
        &files,
        &[],
    )
    .unwrap_or_else(|e| panic!("raised: {e}"));
    assert_eq!(
        out,
        r##"2 first second 2
True False
True True
2
NameError
pkg child
7
TypeError
['a', 'b', 'c'] ['a']
dict_keys(['a']) dict_keys False
True ['_C__x']
"##
    );
}

#[test]
fn cases_from_the_third_review() {
    let out = run(r##"import argparse, time

# exec and eval at module level keep the module's own names.
before = __name__
exec('pass')
exec('made = 1\nif False:\n    before = None')
print(__name__ == before, made, before == __name__, eval('made + 1'))
print('__uast_eval_result__' in dir())
def f():
    v = 1
    exec('v = 2\nw = 3')
    return v, eval('v')
print(f())

# dir() calls what dir names.
def g():
    dir = lambda: ['custom']
    return dir()
def h():
    x = 1
    return dir()
print(g(), h())

# A subcommand's alias after an optional positional.
p = argparse.ArgumentParser()
p.add_argument('maybe', nargs='?')
p.add_subparsers(dest='cmd').add_parser('run', aliases=['r'])
args = p.parse_args(['r'])
print(args.maybe, args.cmd)

# strftime needs a whole time.
try:
    time.strftime('%m-%d', (2024,))
except TypeError:
    print('TypeError')
print(time.strftime('%Y-%m-%d', (2024, 3, 5, 0, 0, 0, 1, 65, 0)))
"##);
    assert_eq!(
        out,
        r##"True 1 True 2
False
(1, 1)
['custom'] ['x']
None r
TypeError
2024-03-05
"##
    );
}

#[test]
fn locals_in_exec_and_first_iterables_where_they_stand() {
    let out = run(r##"x = 1
exec('print("__name__" in locals(), "x" in locals(), "x" in dir())')
print(eval('"__name__" in dir()'), eval('sorted(k for k in locals() if not k.startswith("__"))'))
def f():
    a = 1
    exec('b = 2\nprint(sorted(locals()))')
    return eval('sorted(locals())')
print(f())
class C:
    items = [1, 2]
    doubled = [i * 2 for i in items]
    total = sum(i for i in items)
print(C.doubled, C.total)
def src():
    print('src')
    return [3]
g = (x for x in src())
print('made', [y for y in src()], {k: 1 for k in src()}, {s for s in src()})
print(list(g))
"##);
    assert_eq!(
        out,
        r##"True True True
True ['x']
['a', 'b']
['a']
[2, 4] 3
src
src
src
src
made [3] {3: 1} {3}
[3]
"##
    );
}

#[test]
fn keys_compared_within_their_dict_and_live_keys_views() {
    let out = run(r##"class K:
    def __init__(self, n): self.n = n
    def __hash__(self): return 1
    def __eq__(self, o): return isinstance(o, K) and self.n == o.n
    def __repr__(self): return 'K(%d)' % self.n

# Equality that changed is seen at the next lookup.
a = K(1); b = K(2)
d = {a: 'found'}
other = {b: 'x'}
b.n = 1
print(d[b], b in d, other[b])

# Unrelated dicts' keys are not compared with.
class Bad:
    def __hash__(self): return 7
    def __eq__(self, o): raise ValueError('compared')
first = {Bad(): 1}
second = {Bad(): 2}
print(len(first), len(second))
try:
    first[Bad()] = 3
except ValueError as e:
    print('raised', e)

# Equal objects are one key; colliding unequal ones two.
e = {K(1): 'a', K(2): 'b', K(1): 'c'}
print(len(e), e[K(1)], e[K(2)], (K(2), 1) in {(K(2), 1): 0})
s = {K(1), K(2)}
s.add(K(1))
print(len(s), K(2) in s, K(3) in s)
u = {}
u.update({K(1): 1})
u.update([(K(1), 2)])
print(len(u), u[K(1)])

# A keys view follows its dict.
d = {'a': 1}
v = d.keys()
d['b'] = 2
print(list(v), len(v), 'b' in v, v)
del d['a']
print(sorted(v), v == {'b'})

# A keys view's operators take any iterable.
print(sorted({'a': 1}.keys() | 'bc'), sorted({'a': 1}.keys() | (x for x in 'ab')))
print(sorted({'a': 1, 'b': 2}.keys() & ['b', 'c']), sorted('ab' - {'a': 1}.keys()))
print(sorted({'a': 1}.keys() ^ {'a': 0, 'z': 2}))
try:
    {1} | [2]
except TypeError:
    print('set | list is a TypeError')

# A keys view's class is what type() gives.
w = {'a': 1}.keys()
print(w.__class__ is type(w), type(w).__name__)
"##);
    assert_eq!(
        out,
        r##"found True x
1 1
raised compared
2 c b True
2 True False
1 2
['a', 'b'] 2 True dict_keys(['a', 'b'])
['b'] True
['a', 'b', 'c'] ['a', 'b']
['b'] ['b']
['z']
set | list is a TypeError
True dict_keys
"##
    );
}

#[test]
fn keys_across_containers_pop_and_locals() {
    let out = run(r##"class K:
    def __init__(self, n): self.n = n
    def __hash__(self): return 1
    def __eq__(self, o): return isinstance(o, K) and self.n == o.n

# Equal objects put in separately are one element across containers.
print(len({K(1)} & {K(1)}), len({K(1)} | {K(1)}), {K(1): 7} == {K(1): 7})
print({K(1)} == {K(1)}, {K(1)} <= {K(1), K(2)}, len({K(1)}.union([K(1)])))
print(len({K(1), K(2)}.intersection({K(2)})), {K(1)}.issubset([K(1)]))

# pop and popitem remove the entry they give.
a = K(5); b = K(5)
d = {a: 1}; other = {b: 2}
print(a in other)
k, v = d.popitem()
print(k is a, v, len(d))
s = {a}
print(a in {b}, s.pop() is a, len(s))

# locals() at module level binds what is set in it, takes no arguments,
# and in a class body is the class's names.
exec('locals()["answer"] = 42')
print(answer)
f = locals
try:
    f(1)
except TypeError:
    print('locals(1) is a TypeError')
outer = 1
class C:
    inner = 2
    seen = eval('locals()')
print('inner' in C.seen, 'outer' in C.seen)

# A keys view stored in its own dict.
d = {}
d['self'] = d.keys()
print(list(d['self']))
del d
"##);
    assert_eq!(
        out,
        r##"1 1 True
True True 1
1 True
True
True 1 0
True True 0
42
locals(1) is a TypeError
True False
['self']
"##
    );
}

#[test]
fn a_keys_view_in_its_own_dict_is_collected() {
    let few = watched_after("d = {}\nd['self'] = d.keys()\ndel d\n");
    let many = watched_after(
        "for _ in range(300):\n    d = {}\n    d['self'] = d.keys()\n    s = set()\n    s.add((s, 1)) if False else None\ndel d\n",
    );
    assert!(
        many < few + 50,
        "{many} still watched, against {few} for one"
    );
}

/// Keys made equal by one comparison are checked again by the next, after
/// one of them changed; `exec` in a class body sets class attributes.
#[test]
fn changed_keys_compared_again_and_exec_in_class_bodies() {
    let out = run(r##"class K:
    def __init__(self, n): self.n = n
    def __hash__(self): return 1
    def __eq__(self, o): return isinstance(o, K) and self.n == o.n
a, b = K(1), K(1)
left = {a: 7}; right = {b: 7}
print(left == right)
b.n = 2
print(left == right, {a} == {b}, {K(3)} == {K(3)})
class C:
    exec('x = 1')
    y = x + 1
print(C.x, C.y)
def f():
    exec('z = 5')
    return 'z' in dir()
print(f())
"##);
    assert_eq!(
        out,
        r##"True
False False True
1 2
False
"##
    );
}

/// `exec` with locals and no globals binds in the locals; `global` with
/// separate locals binds in the globals; a "\r\n" cut between reads is one
/// newline; regex subjects and patterns of different types are refused,
/// flags are reported as Python has them, and names of unnamed groups are
/// never the program's.
#[test]
fn exec_locals_newlines_and_regex_types() {
    let out = run(r##"import io, re
w = io.TextIOWrapper(io.BytesIO(b"a\r\nb\rc\r\n"))
print(repr(w.read(2)), repr(w.read(2)), repr(w.read()))
print(re.match(r"(?P<__group1>a)(b)\2", "abb").groupdict())
print(re.compile("a").flags, re.compile(b"a").flags, re.compile("a", re.I).flags, re.compile(b"a", re.I).flags)
try:
    re.compile(b"a").search("a")
except TypeError as e:
    print(e)
try:
    re.compile("a").sub("b", b"a")
except TypeError as e:
    print(e)
d = {}
x0 = 5
exec("y = x0 + 1", None, d)
print(d)
g, l = {}, {}
exec("global z\nz = 3\nw = 4", g, l)
print(g.get("z"), l)
"##);
    assert_eq!(
        out,
        r##"'a\n' 'b\n' 'c\n'
{'__group1': 'a'}
32 0 34 2
cannot use a bytes pattern on a string-like object
cannot use a string pattern on a bytes-like object
{'y': 6}
3 {'w': 4}
"##
    );
}

/// Comparing containers that hold the same object does not hash it again.
#[test]
fn same_key_not_hashed_again() {
    let out = run(r##"class K:
    calls = 0
    def __hash__(self):
        K.calls += 1
        if K.calls > 2:
            raise RuntimeError("hashed again")
        return 1
k = K()
a = {k}; b = {k}
print(a == b, K.calls)
"##);
    assert_eq!(out, "True 2\n");
}

/// An object whose hash changed between two sets is not matched across
/// them; a nested `global` does not move outer names; a split "\r\n"
/// pairs only once; `del` in exec removes from the locals; inline flags
/// are reported.
#[test]
fn changed_hashes_nested_globals_and_inline_flags() {
    let out = run(r##"import io, re
class K:
    h = 1
    def __hash__(self): return K.h
    def __eq__(self, o): return self is o
k = K()
a = {k}
K.h = 2
b = {k}
print(a == b, len(a & b))
g = {'x': 1}; l = {'x': 2}
exec("def f():\n    global x\n    return x", g, l)
print(g['x'], l['x'])
g = {}; l = {}
exec("def f():\n    global y\n    y = 5\nf()", g, l)
print(g.get('y'), 'y' in l)
w = io.TextIOWrapper(io.BytesIO(b"\r\n\n"))
print([w.read(1), w.read(1), w.read(1)])
d = {'x': 1}
exec('del x', None, d)
g = {}; l = {'x': 1}
exec('del x', g, l)
print(d, l)
print(re.compile('(?a)a').flags, re.compile('(?i)a').flags, re.compile('(?x)a').flags, re.compile(b'(?i)a').flags)
"##);
    assert_eq!(
        out,
        r##"False 0
1 2
5 False
['\n', '\n', '']
{} {}
256 34 96 2
"##
    );
}

/// exec keeps what the code put in its dicts directly; a top-level
/// `global` deletes from and assigns to the globals, even with a value
/// the locals already hold.
#[test]
fn exec_direct_writes_and_global_deletion() {
    let out = run(r##"d = {}; g = {'d': d}
exec("d['x'] = 42", g, d)
print(d)
d = {}
exec("d2['x'] = 1", {'d2': d})
print(d)
g = {'x': 1}; l = {'x': 2}
exec('global x\ndel x', g, l)
print('x' in g, l)
g = {'x': 1}; l = {'x': 2}
exec('global x\nx = 2', g, l)
print(g['x'], l)
g = {'x': 1}; l = {'x': 2}
exec('global x\ny = x', g, l)
print(l['y'])
g = {'a': 1}
exec('del a\nb = 2', g)
print('a' in g, g['b'])
g = {'x': 1}; l = {'x': 2}
exec('def f():\n global x\n x = 3\nf()', g, l)
print(g['x'], l['x'])
g = {'x': 1}; l = {'x': 2}
exec("def f():\n    return x\nz = f()", g, l)
print(l['z'])
"##);
    assert_eq!(
        out,
        r##"{'x': 42}
{'x': 1}
False {'x': 2}
2 {'x': 2}
1
False 2
3 2
1
"##
    );
}

/// With separate locals, `del` of a name only the globals hold is a
/// NameError; names the top level declares global live in the globals while
/// the code runs, so its functions see them at once.
#[test]
fn exec_globals_seen_while_running() {
    let out = run(r##"g = {'x': 1}; l = {}
try:
    exec('del x', g, l)
except NameError as e:
    print('NameError')
print(g['x'], l)
g = {'x': 1}; l = {}
exec('global x\nx = 2\ndef f(): return x\ny = f()', g, l)
print(l['y'], g['x'])
g = {}; l = {}
exec('global x\nx = 2\ndef f(): return x\ny = f()', g, l)
print(l['y'], g['x'], 'x' in l)
g = {'x': 1}; l = {'x': 5}
exec('global x\ndel x', g, l)
print('x' in g, l)
"##);
    assert_eq!(out, "NameError\n1 {}\n2 2\n2 2 False\nFalse {'x': 5}\n");
}

/// A class body that declares `global x` deletes the module's `x`; one
/// that does not cannot.
#[test]
fn class_body_global_deletion() {
    let out = run(r##"x = 1
class C:
    global x
    del x
try:
    x
except NameError:
    print('gone')
y = 1
try:
    class D:
        del y
except NameError:
    print('D NameError')
print(y)
"##);
    assert_eq!(out, "gone\nD NameError\n1\n");
}

/// `del` of a name a class body declares nonlocal unbinds the enclosing
/// function's; of a private name it declares global, the mangled one.
#[test]
fn class_body_nonlocal_and_private_global_deletion() {
    let out = run(r##"x = 100
def f():
    x = 1
    class C:
        nonlocal x
        del x
    try:
        return x
    except NameError:
        return 'unbound'
print(f(), x)
__y = 1
_C__y = 2
class C:
    global __y
    del __y
try:
    print(_C__y)
except NameError:
    print('mangled gone')
print(__y)
"##);
    assert_eq!(out, "unbound 100\nmangled gone\n1\n");
}

/// A class body's nonlocal deletion skips enclosing class bodies, is a
/// NameError once the variable is gone, and uses the mangled private name.
#[test]
fn class_body_nonlocal_deletion_edges() {
    let out = run(r##"def f():
    x = 1
    class C:
        nonlocal x
        del x
        try:
            del x
        except NameError:
            print('second del NameError')
f()
def g():
    x = 1
    class Outer:
        x = 2
        class Inner:
            nonlocal x
            del x
    try:
        x
    except NameError:
        print('f x unbound', Outer.x)
g()
def h():
    __x = 10
    _C__x = 20
    class C:
        nonlocal __x
        del __x
    try:
        print(_C__x)
    except NameError:
        print('mangled gone', __x)
h()
"##);
    assert_eq!(
        out,
        "second del NameError\nf x unbound 2\nmangled gone 10\n"
    );
}

/// A class body's nonlocal deletion stops at the nearest variable of that
/// name: unbound there, it is a NameError and an outer one stays.
#[test]
fn class_body_nonlocal_deletion_stops_at_nearest() {
    let out = run(r##"def outer():
    x = 1
    def inner():
        x = 2
        del x
        try:
            class C:
                nonlocal x
                del x
        except NameError:
            print('NameError')
    inner()
    print(x)
outer()
"##);
    assert_eq!(out, "NameError\n1\n");
}

#[test]
fn a_discarded_program_frees_what_it_made() {
    // A class's methods close over the module, which holds the class; a
    // generator object and a bound method hold their own references. All
    // of it goes when the program is discarded, though the caller keeps
    // the module.
    assert!(freed_after_discard(
        r#"
import collections
class C:
    def __init__(self): self.me = self
    def m(self): return x
def gen():
    yield x
x = [C(), collections.OrderedDict(a=1)]
x.append(x)
g = gen()
next(g)
bound = x[0].m
"#
    ));
}

#[test]
fn a_function_defined_in_a_block_is_freed_with_its_call() {
    // The function closes over the `if` block's scope, which is nested in
    // the call's; its name is bound in the call's scope, which then holds
    // it. Jinja's loaders and `list_templates` make functions this way.
    assert!(freed_after_discard(
        r#"
def f(e):
    if e is not None:
        def g():
            return e
    for i in [1]:
        def h():
            return i
    return 0
x = []
f(x)
"#
    ));
}

#[test]
fn the_sys_module_is_freed() {
    // `sys` is in `sys.modules`, which `sys` holds.
    assert!(module_value_freed_after_discard("import sys\n", "sys"));
}

#[test]
fn a_module_kept_past_a_dropped_interpreter_stays_whole() {
    // Only `discard` empties the host's modules; a plain drop leaves a
    // module the caller keeps as it was, and does not need `sys.modules`
    // unborrowed.
    assert_eq!(sys_kept_after_drop(), (true, true));
}

#[test]
fn a_class_and_its_methods_are_freed_together() {
    let few = watched_after("class C:\n    def m(self): pass\ndel C\n");
    assert_eq!(few, 0);
}

#[test]
fn a_lazy_iterator_knows_its_own_class() {
    // `type(x) is map` and `x.__class__ is map` say the same thing, for
    // each iterator that makes its elements when asked.
    let out = run(r##"
m = map(str, [1])
e = enumerate([1])
z = zip([1], [2])
f = filter(None, [0, 1])
print(type(m) is map, m.__class__ is map)
print(type(e) is enumerate, e.__class__ is enumerate)
print(type(z) is zip, z.__class__ is zip)
print(type(f) is filter, f.__class__ is filter)
"##);
    assert_eq!(out, "True True\nTrue True\nTrue True\nTrue True\n");
}

#[test]
fn stop_iteration_from_a_map_or_a_filter_ends_it() {
    // What CPython does: the exception ends the iterator, so `list` stops
    // where it was raised and `next(x, default)` gives its default.
    let out = run(r##"
def f(x):
    if x == 3:
        raise StopIteration
    return x
def keep(x):
    if x == 2:
        raise StopIteration
    return True
print(list(map(f, [1, 2, 3, 4])))
print(list(filter(keep, [1, 2, 3])))
print(list(map(f, [1, 2])))
print(next(map(f, [3]), 'dflt'))
"##);
    assert_eq!(out, "[1, 2]\n[1]\n[1, 2]\ndflt\n");
}

#[test]
fn reversed_calls_a_bound_special_method() {
    // A `staticmethod` or `classmethod` `__reversed__` is bound before it
    // is called, as Python binds a special method.
    let out = run(r##"
class A:
    def __reversed__(self):
        return iter([1, 2])
class S:
    @staticmethod
    def __reversed__():
        return iter([7, 8])
class C:
    @classmethod
    def __reversed__(cls):
        return iter([cls.__name__])
print(list(reversed(A())))
print(list(reversed(S())))
print(list(reversed(C())))
"##);
    assert_eq!(out, "[1, 2]\n[7, 8]\n['C']\n");
}

#[test]
fn a_lazy_iterator_does_not_drain_a_struct_iterator() {
    // `map` over an iterator the library keeps reads nothing until the
    // map is asked, so what is left of the records is still there.
    let out = run(r##"
import struct
records = struct.iter_unpack('<i', b'\x01\x00\x00\x00\x02\x00\x00\x00')
m = map(lambda r: r[0], records)
print(next(m))
print(list(records))
"##);
    assert_eq!(out, "1\n[(2,)]\n");
}

#[test]
fn static_and_class_methods_expose_their_function() {
    let out = run(r##"
def f(x):
    return x
def cm(cls):
    return cls
s = staticmethod(f)
c = classmethod(cm)
print(s.__func__ is f, s.__wrapped__ is f)
print(c.__func__ is cm, c.__wrapped__ is cm)
class N:
    pass
N.cm = classmethod(cm)
print(N.cm.__func__ is cm)
print(N.cm() is N)
"##);
    assert_eq!(out, "True True\nTrue True\nTrue\nTrue\n");
}
