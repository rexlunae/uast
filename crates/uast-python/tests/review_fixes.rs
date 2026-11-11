//! Cases from review of the mojom work: exec and eval scopes, lazy
//! groupby, StopIteration in generators, zlib's checks, subcommands after
//! optional positionals, generator expressions' first iterable,
//! __getattr__ fallback, slice bounds, a namespace as its own key, dir()
//! with nothing given, and zip archives made, read and extracted safely.

mod common;
use common::{run, run_with};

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
