import functools
import gc
import itertools
import re
import sys


class Node:
    def __init__(self, outer=None):
        self.outer = outer
        self.inner = []
        self.extra = None
        if outer is not None:
            outer.inner.append(self)

    def method(self):
        return self

    @property
    def prop(self):
        return self.inner

    def walk(self):
        yield self
        for n in self.inner:
            yield from n.walk()

    def __str__(self):
        return "node"


class Sub(Node):
    def __init__(self, outer=None):
        super().__init__(outer)
        Node.__init__(self, outer)


def tree(cls=Node):
    root = cls()
    for _ in range(3):
        child = cls(root)
        for _ in range(3):
            cls(child)
    return root


def t_base(root):
    pass

def t_closure(root):
    root.extra = lambda: root

def t_partial(root):
    root.extra = functools.partial(Node.method, root)

def t_bound(root):
    root.extra = root.method

def t_gen_unfinished(root):
    g = root.walk()
    next(g)
    root.extra = None

def t_gen_stored(root):
    g = root.walk()
    next(g)
    root.extra = g

def t_any(root):
    any(n is root for n in root.walk())

def t_genexp_break(root):
    for n in (m for m in root.inner):
        break

def t_next_default(root):
    next((n for n in root.inner if n is None), None)

def t_exception(root):
    try:
        raise KeyError(root)
    except KeyError as e:
        root.extra = e

def t_exception_plain(root):
    try:
        {}[root]
    except KeyError:
        pass

def t_raise_through(root):
    def inner():
        local = root
        raise ValueError("x")
    try:
        inner()
    except ValueError:
        pass

def t_sorted(root):
    root.extra = sorted(root.inner, key=lambda n: id(n))

def t_map(root):
    root.extra = map(lambda n: n, root.inner)

def t_zip(root):
    root.extra = zip(root.inner, root.inner)

def t_filter(root):
    root.extra = filter(None, root.inner)

def t_enumerate(root):
    root.extra = enumerate(root.inner)

def t_iter(root):
    root.extra = iter(root.inner)

def t_chain(root):
    root.extra = itertools.chain(root.inner, [root])

def t_format(root):
    root.extra = "{} {}".format(root, root.inner[0]) + "%s" % root + f"{root}"

def t_property(root):
    root.extra = root.prop

def t_with(root):
    class M:
        def __enter__(self):
            return root
        def __exit__(self, *a):
            return False
    with M() as r:
        r.extra = r

def t_dictviews(root):
    d = {root: root}
    root.extra = (d.keys(), d.values(), d.items())

def t_set(root):
    root.extra = {root, root.inner[0]}

def t_frozenset(root):
    root.extra = frozenset([root])

def t_kwargs(root):
    def f(*args, **kwargs):
        return (args, kwargs)
    root.extra = f(root, key=root)

def t_default_arg(root):
    def f(x=root):
        return x
    root.extra = f

def t_nested_closure(root):
    def outer():
        def inner():
            return root
        return inner
    root.extra = outer()

def t_class_in_func(root):
    class Local:
        owner = root
        def get(self):
            return root
    root.extra = Local()

def t_super(root):
    pass

def t_staticmethod(root):
    class Local:
        @staticmethod
        def s():
            return root
        @classmethod
        def c(cls):
            return root
    root.extra = (Local.s, Local.c)

def t_getattr(root):
    root.extra = getattr(root, "method")

def t_dict_get_method(root):
    d = {1: root}
    root.extra = d.get

def t_list_append_method(root):
    root.extra = root.inner.append

def t_slots(root):
    class S:
        __slots__ = ("a",)
    s = S()
    s.a = root
    root.extra = s

def t_namedtuple(root):
    import collections
    P = collections.namedtuple("P", "a b")
    root.extra = P(root, root)

def t_namedtuple_type(root):
    # A named tuple type that keeps members read from itself, which each
    # hold it, and the tree.
    import collections
    P = collections.namedtuple("P", "a b")
    P.specialize = P.__class_getitem__
    P.again = P._make
    P.maker = P.__new__
    P.count_of = P.count
    P.root = root
    root.extra = P

def t_namedtuple_defaults(root):
    # A named tuple type whose default holds the type, its `__new__`, a
    # class deriving from it and the tree.
    import collections
    held = [root]
    P = collections.namedtuple("P", "a b", defaults=(held,))
    class Q(P): pass
    held.extend([P, P.__new__, Q])
    root.extra = held

def t_namedtuple_own_tuple(root):
    # A named tuple type that holds one of its own tuples, with the tree
    # in it, and made others that are gone.
    import collections
    P = collections.namedtuple("P", "a b")
    P(1, 2)
    P.one = P(root, 2)

def t_namedtuple_reached(root):
    # A named tuple the tree holds, whose type holds the tree.
    import collections
    P = collections.namedtuple("P", "a b")
    P.root = root
    root.extra = P(1, 2)

def t_namedtuple_empty(root):
    # A named tuple type of no fields that holds one of its tuples, which
    # holds nothing of its own, and the tree.
    import collections
    E = collections.namedtuple("E", "")
    E.empty = E()
    E.root = root
    root.extra = E

def t_namedtuple_methods(root):
    # A named tuple type that holds methods of its own tuples.
    import collections
    P = collections.namedtuple("P", "a b")
    P.replacer = P(root, 2)._replace
    P.as_dict = P(root, 2)._asdict
    P.make_of = P(root, 2)._make
    root.extra = P

def t_reduce(root):
    root.extra = functools.reduce(lambda acc, n: acc + [n], root.inner, [])

def t_lru(root):
    @functools.lru_cache(maxsize=None)
    def f(x):
        return root
    f(1)
    root.extra = f

def t_wraps(root):
    def deco(fn):
        @functools.wraps(fn)
        def w(*a):
            return fn(*a)
        return w
    @deco
    def f():
        return root
    root.extra = f

def t_join_gen(root):
    root.extra = ", ".join(str(n) for n in root.walk())

def t_listcomp(root):
    root.extra = [n for n in root.walk() if n is not None]

def t_dictcomp(root):
    root.extra = {id(n): n for n in root.walk()}

def t_isinstance(root):
    assert isinstance(root, (Node, int, str))

def t_ordered(root):
    import collections
    d = collections.OrderedDict()
    d[1] = root
    dd = collections.defaultdict(list)
    dd[1].append(root)
    root.extra = (d, dd)

def t_copy(root):
    import copy
    root.extra = copy.copy(root)

def t_stringio(root):
    import io
    b = io.StringIO()
    b.write("x")
    root.extra = (b, b.write)

def t_re(root):
    m = re.match("(a)", "a")
    root.extra = (m, re.compile("a").sub)

def t_finditer(root):
    # Matches yet to be looked for keep what they are looked for in: a
    # buffer that holds the iterator and the tree.
    class Buffer(bytearray): pass
    held = Buffer(b"aa")
    held.matches = re.finditer(b"a", held)
    held.first = next(held.matches)
    held.root = root
    root.extra = held.matches

def t_setattr_dict(root):
    root.__dict__["z"] = root
    setattr(root, "w", root.__dict__)

def t_contextlib(root):
    import contextlib
    @contextlib.contextmanager
    def cm():
        yield root
    with cm() as r:
        pass

def t_try_finally_gen(root):
    def g():
        try:
            yield root
        finally:
            pass
    it = g()
    next(it)

def t_callable_obj(root):
    class C:
        def __call__(self):
            return root
    root.extra = C()

def t_lambda_default(root):
    root.extra = [lambda n=n: n for n in root.inner]

def t_method_in_dict(root):
    root.extra = {"m": root.method, "w": root.walk}

def t_abc(root):
    import abc
    class A(abc.ABC):
        @abc.abstractmethod
        def f(self): ...
    class B(A):
        def f(self):
            return root
    root.extra = B()

def t_dict_held(root):
    root.extra = (root.__dict__,)

def t_function_dict(root):
    def f():
        return root
    f.tag = root
    root.extra = [f.__dict__]

def t_iter_used(root):
    it = iter([root, root.inner])
    next(it)
    root.extra = it

def t_gen_in_loop(root):
    def g():
        for n in (1, 2, 3):
            yield root
    it = g()
    next(it)
    root.extra = it

def t_gen_delegating(root):
    def inner():
        yield root
        yield root
    def outer():
        yield from inner()
    it = outer()
    next(it)
    root.extra = it

def t_gen_handling(root):
    def g():
        try:
            raise KeyError(root)
        except KeyError as e:
            yield e
    it = g()
    root.extra = [it, next(it)]

def t_gen_deep(root):
    g = root.walk()
    next(g)
    next(g)
    next(g)
    root.extra = g

def t_gen_from_list(root):
    def delegate(items):
        yield from items
    items = [root, root]
    it = delegate(items)
    next(it)
    items.append(it)

def t_gen_from_tuple(root):
    def delegate():
        yield from (0, root, root)
    it = delegate()
    next(it)
    root.extra = it

def t_gen_from_iterator(root):
    class Each:
        def __init__(self):
            self.left = [root, root]
            self.extra = None
        def __iter__(self):
            return self
        def __next__(self):
            if not self.left:
                raise StopIteration
            return self.left.pop()
    def delegate(source):
        yield from source
    source = Each()
    it = delegate(source)
    next(it)
    source.extra = it

def t_gen_from_itself(root):
    def delegate(box):
        yield from tuple(box)
    box = [root]
    it = delegate(box)
    box.append(it)
    next(it)

def t_gen_for_list(root):
    def each(items):
        for item in items:
            yield 0
    items = [0, root]
    it = each(items)
    next(it)
    items.append(it)

def t_gen_for_rest(root):
    def each():
        for item in (0, root, root):
            yield item
    it = each()
    next(it)
    root.extra = it

def t_gen_for_nested(root):
    def each(items):
        for item in items:
            for other in items:
                yield 0
    items = [0, root]
    it = each(items)
    next(it)
    items.append(it)

def t_gen_for_lazy(root):
    def each(items):
        for place, item in enumerate(items):
            for pair in zip(items, map(str, filter(None, reversed(items)))):
                yield 0
    items = [0, root]
    it = each(items)
    next(it)
    items.append(it)

def t_gen_for_variable(root):
    def each(items):
        for item in items:
            yield 0
    it = each([root, root])
    next(it)
    root.extra = it

def t_gen_for_closure(root):
    def each(items):
        for item in items:
            for other in items:
                yield lambda: (item, other)
    it = each([root])
    root.extra = next(it), it

def t_lazy_in_its_source(root):
    items = [root]
    made = zip(items, enumerate(items), map(id, filter(None, items)), reversed(items))
    next(made)
    items.append(made)

def t_lazy_function(root):
    def keep(item):
        return made, root
    made = map(keep, [0])
    root.extra = filter(keep, [0])

def t_gen_exec(root):
    def g():
        me = held[0]
        keep = root
        exec("pass")
        yield me
    held = []
    held.append(g())
    next(held[0])

def t_gen_locals(root):
    def g():
        keep = root
        seen = (len(locals()), len(dir()), eval("keep"), exec("keep.extra = keep"))
        yield seen
    it = g()
    next(it)
    root.extra = it

