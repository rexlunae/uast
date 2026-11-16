"""Lists are gone through as they are at each step, and an iterator
keeps what it has not given.

A `for` over a list reads the list at each turn, so what the body adds,
takes out or changes is what later turns meet; an iterator object goes on
from where a loop or a search left it, and once it has run out it stays
run out. Each case prints what CPython prints.
"""

import array
import collections
import itertools


def attempt(name, f):
    try:
        print(name, repr(f()))
    except Exception as e:
        print(name, type(e).__name__, e)


def appended():
    l = [1, 2, 3]
    seen = []
    for x in l:
        seen.append(x)
        if x == 2:
            l.append(8)
        if x == 1:
            l[2] = 7
    return seen, l


def worklist():
    todo = ['a']
    seen = []
    for item in todo:
        seen.append(item)
        if len(item) < 4:
            todo.append(item + 'a')
            todo.append(item + 'b')
    return len(seen), seen[:7]


def removed():
    l = [1, 2, 3, 4, 5, 6]
    seen = []
    for x in l:
        seen.append(x)
        if x % 2 == 0:
            l.remove(x)
    return seen, l


def popped():
    l = [1, 2, 3, 4]
    seen = []
    for x in l:
        seen.append(x)
        l.pop()
    return seen, l


def cleared():
    l = [1, 2, 3]
    seen = []
    for x in l:
        seen.append(x)
        l.clear()
    return seen, l


def inserted():
    l = [1, 2, 3]
    seen = []
    for x in l:
        seen.append(x)
        if len(l) < 6:
            l.insert(0, 0)
    return seen, l


def rebound():
    l = [1, 2, 3]
    seen = []
    for x in l:
        seen.append(x)
        l = [9, 9]
    return seen, l


def sliced():
    l = [1, 2, 3]
    seen = []
    for x in l[:]:
        seen.append(x)
        l.append(x)
    return seen, l


def stepped():
    l = [1, 2]
    it = iter(l)
    first = next(it)
    l.append(3)
    rest = list(it)
    l.append(4)
    return first, rest, list(it), next(it, 'done')


def exhausted():
    l = [1]
    it = iter(l)
    a = list(it)
    l.append(2)
    return a, list(it), next(it, 'done')


def shrunk():
    l = [1, 2, 3]
    it = iter(l)
    next(it)
    del l[1:]
    return next(it, 'done'), l


def comprehension():
    l = [1, 2, 3]
    return [l.append(x * 10) or x for x in l if x < 100 and len(l) < 6], l


def generated():
    l = [1, 2]
    g = (x for x in l)
    l.append(3)
    return list(g)


def nested():
    l = [1, 2]
    out = []
    for x in l:
        for y in l:
            out.append((x, y))
        if len(l) < 3:
            l.append(3)
    return out


def subclass():
    class L(list):
        pass
    l = L([1, 2])
    out = []
    for x in l:
        out.append(x)
        if x == 1:
            l.append(3)
    return out


def unpacked():
    l = [(1, 2)]
    out = []
    for a, b in l:
        out.append(a + b)
        if len(l) < 3:
            l.append((a + 1, b + 1))
    return out


def with_else():
    l = [1]
    out = []
    for x in l:
        out.append(x)
        if x < 3:
            l.append(x + 1)
    else:
        out.append('else')
    return out


def tuple_loop():
    t = (1, 2)
    out = []
    for x in t:
        out.append(x)
        t = t + (3,)
    return out, t


def in_iter():
    l = [1, 2, 3]
    it = iter(l)
    return 2 in it, list(it), 9 in it, list(it)


def extended_from_iter():
    l = [1, 2, 3]
    it = iter(l)
    next(it)
    m = []
    m.extend(it)
    return m, list(it)


def str_join():
    l = ['a', 'b']
    it = iter(l)
    next(it)
    l.append('c')
    return ''.join(it), sum(iter([1, 2])), sorted(iter([2, 1])), tuple(iter(l)), max(iter(l)), dict(iter([('a', 1)])), set(iter([1]))


def two_iters():
    l = [1, 2, 3]
    a = iter(l)
    b = iter(l)
    next(a)
    return next(b), next(a), next(b)


def set_item_loop():
    l = [1, 2, 3]
    for i, x in enumerate(l):
        l[i] = x * 2
    return l


def del_while():
    l = [1, 2, 3, 4]
    for x in l:
        if x == 2:
            del l[0]
    return l


def sort_in_loop():
    l = [3, 1, 2]
    out = []
    for x in l:
        out.append(x)
        l.sort()
    return out, l


def star_loop():
    l = [1, 2]
    it = iter(l)
    l.append(3)
    a, *b = it
    return a, b, (lambda *args: args)(*iter(l))


def dict_values_loop():
    d = {'a': [1]}
    out = []
    for x in d['a']:
        out.append(x)
        if x < 3:
            d['a'].append(x + 1)
    return out


def attr_loop():
    class Box:
        def __init__(self):
            self.items = [1]
    box = Box()
    out = []
    for x in box.items:
        out.append(x)
        if x < 3:
            box.items.append(x + 1)
    return out


def while_pop():
    l = [1, 2, 3]
    out = []
    while l:
        out.append(l.pop(0))
    return out


def broke():
    it = iter([1, 2, 3, 4, 5])
    seen = []
    for x in it:
        seen.append(x)
        if x == 2:
            break
    return seen, list(it), list(it)


def broke_twice():
    it = iter([1, 2, 3, 4, 5, 6])
    a = []
    for x in it:
        a.append(x)
        if x == 2:
            break
    b = []
    for x in it:
        b.append(x)
        if x == 4:
            break
    return a, b, next(it), next(it), next(it, 'done'), next(it, 'still')


def member():
    it = iter([1, 2, 3, 4])
    return 2 in it, list(it)


def member_missing():
    it = iter([1, 2, 3, 4])
    return 9 in it, list(it), 9 not in it


def not_member():
    it = iter([1, 2, 3, 4])
    return 3 not in it, list(it)


def nexts():
    l = [1, 2]
    it = iter(l)
    a = next(it)
    l.append(3)
    b = next(it)
    c = next(it)
    d = next(it, None)
    l.append(4)
    return a, b, c, d, next(it, 'gone'), list(it)


def dunder():
    l = [1, 2, 3]
    it = l.__iter__()
    a = it.__next__()
    l.insert(0, 0)
    return a, it.__next__(), it.__next__(), it.__next__(), next(it, 'end'), iter(it) is it, it.__iter__() is it


def shared():
    l = [1, 2, 3, 4, 5, 6]
    it = iter(l)
    pairs = []
    for x in it:
        pairs.append((x, next(it)))
    return pairs


def shared_odd():
    it = iter([1, 2, 3])
    out = []
    for x in it:
        out.append((x, next(it)))
    return out


def inner_drains():
    it = iter([1, 2, 3, 4, 5])
    out = []
    for x in it:
        for y in it:
            out.append((x, y))
            if y == 3:
                break
    return out


def grown_iter():
    l = [1]
    it = iter(l)
    out = []
    for x in it:
        out.append(x)
        if x < 4:
            l.append(x + 1)
    l.append(99)
    return out, list(it), l


def cleared_iter():
    l = [1, 2, 3]
    it = iter(l)
    next(it)
    l.clear()
    a = next(it, 'none')
    l.extend([7, 8, 9])
    return a, list(it)


def shrunk_then_grown():
    l = [1, 2, 3]
    it = iter(l)
    next(it); next(it)
    del l[1:]
    l.extend([7, 8, 9])
    return list(it)


def comp_over_iter():
    it = iter([1, 2, 3, 4])
    first = [x for x in it if x < 3]
    return first, list(it)


def gen_over_iter():
    it = iter([1, 2, 3, 4])
    g = (x * 2 for x in it)
    a = next(g)
    b = next(it)
    return a, b, list(g), list(it)


def tuple_iter():
    it = iter((1, 2, 3))
    a = []
    for x in it:
        a.append(x)
        break
    return a, tuple(it), tuple(it)


def str_iter():
    it = iter('abc')
    for c in it:
        break
    return c, ''.join(it), 'b' in iter('abc')


def bytes_iter():
    it = iter(b'abc')
    return next(it), list(it)


def dict_iter():
    d = {'a': 1, 'b': 2, 'c': 3}
    it = iter(d)
    for k in it:
        break
    return k, list(it), list(it)


def set_iter():
    it = iter({1})
    return next(it), next(it, 'none')


def bytearray_live():
    b = bytearray(b'ab')
    out = []
    for x in b:
        out.append(x)
        if len(b) < 5:
            b.append(x + 2)
    return out, b


def bytearray_iter():
    b = bytearray(b'abc')
    it = iter(b)
    a = next(it)
    b[1] = 122
    return a, list(it), next(it, 'none')


class Declines(bytearray):
    def __mul__(self, other):
        return NotImplemented


def bytearray_grown():
    out = []
    for grow in (lambda b: b.extend(b'cd'), lambda b: b.__iadd__(b'cd'), lambda b: b.__imul__(2),
                 lambda b: b.insert(0, 120), lambda b: b.clear(), lambda b: b.pop(),
                 lambda b: b.__setitem__(slice(1, 1), b'xyz'), lambda b: b.__delitem__(slice(0, 1))):
        b = bytearray(b'ab')
        going = iter(b)
        first = next(going)
        grow(b)
        out.append((first, list(going), bytes(b)))
    return out


def bytearray_in_place():
    b = bytearray(b'ab')
    going = iter(b)
    next(going)
    b *= 2
    first = list(going)
    b = bytearray(b'ab')
    going = iter(b)
    next(going)
    b += b'cd'
    second = list(going)
    b = Declines(b'ab')
    kept = b
    going = iter(b)
    next(going)
    b *= 2
    return first, second, kept is b, list(going), bytes(b)


class L(list):
    pass


class Own(list):
    def __iter__(self):
        return iter([9, 8, 7])


def sub_live():
    l = L([1, 2])
    out = []
    for x in l:
        out.append(x)
        if x < 4:
            l.append(x + 2)
    return out, l


def sub_iter():
    l = L([1, 2, 3])
    it = iter(l)
    for x in it:
        break
    l.append(4)
    return list(it), [x for x in Own([1])], list(iter(Own([1])))


def unpack_iter():
    it = iter([1, 2, 3, 4])
    a, b = next(it), next(it)
    c, d = it
    return a, b, c, d, list(it)


def unpack_star():
    it = iter([1, 2, 3, 4])
    a, *rest = it
    return a, rest, list(it)


def unpack_short():
    it = iter([1, 2, 3])
    try:
        a, b = it
    except ValueError as e:
        return str(e), list(it)


def call_star():
    it = iter([1, 2, 3])
    next(it)
    return max(*it), list(it)


def extend_from_iter():
    l = [1, 2, 3]
    m = []
    m.extend(iter(l))
    it = iter(l)
    next(it)
    m += it
    return m, list(it)


def list_of_iter():
    l = [1, 2, 3]
    it = iter(l)
    next(it)
    return list(it), tuple(it), sorted(iter([3, 1, 2])), sum(iter([1, 2, 3])), set(iter([1, 1])), dict(iter([(1, 2)])), ''.join(iter(['a', 'b'])), len(list(iter([]))), any(iter([0, 1])), all(iter([1, 0]))


def for_else():
    it = iter([1, 2])
    for x in it:
        pass
    else:
        tail = list(it)
    return x, tail


def sorting():
    l = [3, 1, 2]
    out = []
    for x in l:
        out.append(x)
        l.sort()
    return out, l


def reversing():
    l = [1, 2, 3]
    out = []
    for x in l:
        out.append(x)
        if x == 1:
            l.reverse()
    return out


def slice_assign():
    l = [1, 2, 3]
    out = []
    for x in l:
        out.append(x)
        if x == 1:
            l[:] = [1, 20, 30, 40]
    return out


def aug():
    l = [1, 2]
    out = []
    for x in l:
        out.append(x)
        if len(l) < 4:
            l += [x * 10]
    return out, l


def star_expr():
    it = iter([1, 2, 3])
    return [*it], [*it], (*iter('ab'),)


def nested_same():
    l = [1, 2]
    out = []
    for x in l:
        for y in l:
            out.append((x, y))
        if x == 1:
            l.append(3)
    return out


def two_cursors():
    l = [1, 2, 3]
    a, b = iter(l), iter(l)
    next(a)
    return next(b), next(a), list(b), list(a), a is b


def deque_iter():
    d = collections.deque([1, 2, 3])
    it = iter(d)
    return next(it), list(it)


def array_iter():
    a = array.array('B', [1, 2, 3])
    it = iter(a)
    return next(it), list(it)


def chained():
    l = [1, 2]
    it = itertools.chain(l, iter([3]))
    out = []
    for x in it:
        out.append(x)
        if x == 1:
            l.append(9)
    return out


def islice():
    it = iter([1, 2, 3, 4, 5])
    return list(itertools.islice(it, 2)), list(it)


def enumerate_break():
    l = ['a', 'b', 'c']
    for i, x in enumerate(l):
        if i == 1:
            break
    return i, x


def generator_feeds():
    def gen(l):
        for x in l:
            yield x
    l = [1, 2]
    g = gen(l)
    a = next(g)
    l.append(3)
    return a, list(g)


def listcomp_grows():
    l = [1, 2, 3]
    return [l.pop() for x in l], l


def while_iter():
    it = iter([1, 2, 3])
    out = []
    while True:
        try:
            out.append(next(it))
        except StopIteration:
            break
    return out, next(it, 'x')


attempt('appended', appended)
attempt('worklist', worklist)
attempt('removed', removed)
attempt('popped', popped)
attempt('cleared', cleared)
attempt('inserted', inserted)
attempt('rebound', rebound)
attempt('sliced', sliced)
attempt('stepped', stepped)
attempt('exhausted', exhausted)
attempt('shrunk', shrunk)
attempt('comprehension', comprehension)
attempt('generated', generated)
attempt('nested', nested)
attempt('subclass', subclass)
attempt('unpacked', unpacked)
attempt('with else', with_else)
attempt('tuple loop', tuple_loop)
attempt('in iter', in_iter)
attempt('extended from iter', extended_from_iter)
attempt('str join', str_join)
attempt('two iters', two_iters)
attempt('set item loop', set_item_loop)
attempt('del while', del_while)
attempt('sort in loop', sort_in_loop)
attempt('star loop', star_loop)
attempt('dict values loop', dict_values_loop)
attempt('attr loop', attr_loop)
attempt('while pop', while_pop)
attempt('broke', broke)
attempt('broke twice', broke_twice)
attempt('member', member)
attempt('member missing', member_missing)
attempt('not member', not_member)
attempt('nexts', nexts)
attempt('dunder', dunder)
attempt('shared', shared)
attempt('shared odd', shared_odd)
attempt('inner drains', inner_drains)
attempt('grown iter', grown_iter)
attempt('cleared iter', cleared_iter)
attempt('shrunk then grown', shrunk_then_grown)
attempt('comp over iter', comp_over_iter)
attempt('gen over iter', gen_over_iter)
attempt('tuple iter', tuple_iter)
attempt('str iter', str_iter)
attempt('bytes iter', bytes_iter)
attempt('dict iter', dict_iter)
attempt('set iter', set_iter)
attempt('bytearray live', bytearray_live)
attempt('bytearray iter', bytearray_iter)
attempt('bytearray grown', bytearray_grown)
attempt('bytearray in place', bytearray_in_place)
attempt('sub live', sub_live)
attempt('sub iter', sub_iter)
attempt('unpack iter', unpack_iter)
attempt('unpack star', unpack_star)
attempt('unpack short', unpack_short)
attempt('call star', call_star)
attempt('extend from iter', extend_from_iter)
attempt('list of iter', list_of_iter)
attempt('for else', for_else)
attempt('sorting', sorting)
attempt('reversing', reversing)
attempt('slice assign', slice_assign)
attempt('aug', aug)
attempt('star expr', star_expr)
attempt('nested same', nested_same)
attempt('two cursors', two_cursors)
attempt('deque iter', deque_iter)
attempt('array iter', array_iter)
attempt('chained', chained)
attempt('islice', islice)
attempt('enumerate break', enumerate_break)
attempt('generator feeds', generator_feeds)
attempt('listcomp grows', listcomp_grows)
attempt('while iter', while_iter)
