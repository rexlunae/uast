//! What the mojom C++ generator needs to render its precompiled templates:
//! modules imported from a zip through a package's __path__, module
//! namespaces their functions see, keys by __hash__, tracebacks, function
//! __dict__, private names, and super() reaching object.

mod common;
use common::run;

#[test]
fn what_the_mojom_generator_needs() {
    let out = run(r##"
import functools, sys, types, zipfile

# A package the program makes, whose modules are in a zip archive.
with zipfile.ZipFile('templates.zip', 'w', zipfile.ZIP_DEFLATED) as z:
    z.writestr('tmpl_a.py', 'name = "a"\ndef root():\n    return environment + "!"\n')
class _TemplateModule(types.ModuleType):
    pass
mod = _TemplateModule('_templates')
mod.__path__ = ['templates.zip']
sys.modules['_templates'] = mod
found = __import__('_templates.tmpl_a', None, None, ['root'])
print(found.name, mod.__name__, '_templates' in sys.modules)
# What is set in a module's namespace its functions see.
found.__dict__['environment'] = 'env'
print(found.root())

# Keys views with sets, and __debug__.
print(sorted({'a', 'b', 'c'} - {'b': 1}.keys()), __debug__)

# A function's __dict__ is its own: wraps carries attributes over.
def marked(f):
    f.jinja_pass_arg = 'eval_context'
    return f
@marked
def normal(x):
    return x
@functools.wraps(normal)
def wrapper(*args):
    return normal(*args)
print(wrapper.jinja_pass_arg, wrapper.__name__, '$code' in normal.__dict__)

# Tracebacks: one per call the exception came up through.
def fail():
    raise ValueError('no')
try:
    fail()
except ValueError:
    tb = sys.exc_info()[2]
    depth = 0
    while tb is not None:
        depth += 1
        tb = tb.tb_next
    print('frames', depth)

# Keys by the class's own hash and equality.
class Kind:
    def __init__(self, spec):
        self.spec = spec
    def __eq__(self, other):
        return isinstance(other, Kind) and self.spec == other.spec
    def __hash__(self):
        return hash((self.spec,))
class Field(Kind):
    def __hash__(self):
        return super(Kind, self).__hash__()
table = {Kind('u64'): 'uint64_t'}
print(table[Kind('u64')], Kind('u64') in table, len({Kind('a'), Kind('a')}))
f = Field('x')
print(hash(f) == id(f) or hash(f) == hash(f), {f: 1}[f])

# str() of an object without __str__ is its repr.
class Shown:
    def __repr__(self):
        return 'Shown()'
    def __str__(self):
        return 'str of ' + super().__str__()
print(str(Shown()))

# Private names are the class's own.
class Namespace:
    def __init__(self, **kw):
        self.__attrs = dict(kw)
    def __getattribute__(self, name):
        if name in {'_Namespace__attrs', '__class__'}:
            return object.__getattribute__(self, name)
        try:
            return self.__attrs[name]
        except KeyError:
            raise AttributeError(name) from None
    def __secret(self):
        return 'secret'
n = Namespace(a=1)
print(n.a, hasattr(Namespace, '_Namespace__secret'), hasattr(Namespace, '__secret'))
"##);
    assert_eq!(
        out,
        r##"a _templates True
env!
['a', 'c'] True
eval_context normal False
frames 2
uint64_t True 1
True 1
str of Shown()
1 True False
"##
    );
}
