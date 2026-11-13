//! What ply and the mojom parser need of the language and library: dir(),
//! bound methods and docstrings, __getattribute__, slices of objects,
//! lastindex, warnings, a process pool, and modules as keys.

mod common;
use common::run;

#[test]
fn what_the_mojom_parser_needs() {
    let out = run(r##"
import collections, logging, multiprocessing, re, sys, types, warnings

# dir() of an object, its class and its bases.
class Base:
    t_A = 'a'
class Lexer(Base):
    t_B = 'b'
    def __init__(self):
        self.x = 1
    def t_C(self, t):
        """c+"""
        local = t
        return local
print([n for n in dir(Lexer()) if not n.startswith('__')])

# Bound methods: calling, their function's attributes and docstrings.
def regex(r):
    def mark(f):
        f.regex = r
        return f
    return mark
class Rules:
    @regex('x+')
    def t_X(self, t):
        return t
    def p_rule(self, p):
        """rule : A
                | B"""
        value = p
        return value
r = Rules()
print(hasattr(r.t_X, '__call__'), r.t_X.regex, r.p_rule.__doc__, r.p_rule.__self__ is r)
print(type(r.t_X) in (types.FunctionType, types.MethodType), type(len) is types.BuiltinFunctionType)

# A class that says how every member is read.
class Null:
    def __getattribute__(self, name):
        return self
    def __call__(self, *args, **kwargs):
        return self
n = Null()
print(n.info('%s', 1) is n)
class Some:
    def __init__(self):
        self.x = 3
    def __getattribute__(self, name):
        if name == 'y':
            return 7
        return object.__getattribute__(self, name)
print(Some().x, Some().y)

# Modules are keys by identity, and print as modules.
seen = {sys, re}
print(sys in seen, len(seen), repr(sys).startswith("<module 'sys'"))

# A container that holds itself.
a = [1]
a.append(a)
d = {}
d['d'] = d
print(a, d)

# Slices of the program's own values.
class Seq:
    def __init__(self, items):
        self.items = items
    def __getitem__(self, n):
        if isinstance(n, slice):
            return [i * 10 for i in self.items[n]]
        return self.items[n]
    def __iter__(self):
        return self.items.__iter__()
s = Seq([1, 2, 3, 4])
print(s[1:3], s[::-2], s[0], slice(2).indices(5), slice(-9, None, -1).indices(4), list(s))

# The group that closed last.
m = re.match(r'(?P<A>x(y))|(?P<B>z)', 'xy')
print(m.lastindex, m.lastgroup, re.match(r'(a)()', 'a').lastindex)

# A pool that runs its tasks here.
with multiprocessing.Pool(2) as pool:
    print(list(pool.imap_unordered(abs, [-1, -2])), pool.map(len, ['ab']))
print(multiprocessing.get_start_method() in ('fork', 'spawn', 'forkserver'))

# Warnings: recorded, filtered, raised.
with warnings.catch_warnings(record=True) as caught:
    warnings.simplefilter('always')
    warnings.warn('careful', DeprecationWarning)
print([(w.category.__name__, str(w.message)) for w in caught])
warnings.simplefilter('error')
try:
    warnings.warn('stop')
except UserWarning as e:
    print('raised', e)
warnings.resetwarnings()

# Counting and defaults.
c = collections.Counter('abca')
dd = collections.defaultdict(list, {'k': [0]})
dd['k'].append(1)
dd['new'].append(2)
print(c['a'], c['z'], sorted(dd.items()))

# Logging to a stream below the level is quiet.
logging.basicConfig(level=logging.WARNING, stream=sys.stdout, format='%(levelname)s %(message)s')
logging.info('hidden')
logging.warning('shown %d', 1)

# Raised again from a handler, the exception keeps where it came from.
class Context:
    def __enter__(self):
        return self
    def __exit__(self, *exc):
        return False
def inner():
    return {}[[]]
def outer():
    with Context():
        inner()
try:
    outer()
except TypeError:
    print('kept')
"##);
    assert_eq!(
        out,
        r##"['t_A', 't_B', 't_C', 'x']
True x+ rule : A
| B True
True True
True
3 7
True 2 True
[1, [...]] {'d': {...}}
[20, 30] [40, 20] 1 (0, 2, 1) (-1, -1, -1) [1, 2, 3, 4]
1 A 2
[1, 2] [2]
True
[('DeprecationWarning', 'careful')]
raised stop
2 0 [('k', [0, 1]), ('new', [2])]
WARNING shown 1
kept
"##
    );
}

#[test]
fn source_nests_as_deeply_as_it_likes() {
    // A sum of a thousand terms is a thousand deep, and each branch of a
    // chain of conditions is in the one before it: generated scripts have
    // both, and a test's thread has a small stack.
    let sum: Vec<String> = (0..1000).map(|n| n.to_string()).collect();
    let mut source = format!("print({})\n", sum.join(" + "));
    source.push_str("def pick(n):\n    if n == 0:\n        return 'p0'\n");
    for k in 1..600 {
        source.push_str(&format!("    elif n == {k}:\n        return 'p{k}'\n"));
    }
    source.push_str("print(pick(0), pick(599), pick(600))\n");
    source.push_str(&format!(
        "print({}7{})\n",
        "abs(".repeat(150),
        ")".repeat(150)
    ));
    assert_eq!(run(&source), "499500\np0 p599 None\n7\n");
}
