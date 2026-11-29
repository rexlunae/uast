"""While anything holds the bytes of a bytearray or an array (a view, a
search going through them), it may not change its size, as CPython's may
not move them; and a view whose own bytes are held may not be released.
What holds them lets go when it is released, runs out or is freed."""

import array
import gc
import re
import struct


def tryit(label, f):
    try:
        print(label, 'ok', f())
    except Exception as e:
        print(label, type(e).__name__, e)


# Each way of changing a bytearray's size, while a view holds it; those
# that keep its size may.
b = bytearray(b'abc')
m = memoryview(b)
tryit('append', lambda: b.append(1))
tryit('extend', lambda: b.extend(b'x'))
tryit('extend a list', lambda: b.extend([1, 2]))
tryit('+=', lambda: b.__iadd__(b'x'))
tryit('*= 2', lambda: b.__imul__(2))
tryit('*= 1', lambda: b.__imul__(1))
tryit('del an item', lambda: b.__delitem__(0))
tryit('del a slice', lambda: b.__delitem__(slice(0, 2)))
tryit('del no slice', lambda: b.__delitem__(slice(0, 0)))
tryit('del a stepped slice', lambda: b.__delitem__(slice(None, None, 2)))
tryit('del no stepped slice', lambda: b.__delitem__(slice(5, None, 2)))
tryit('slice, as long', lambda: b.__setitem__(slice(0, 1), b'z'))
tryit('slice, longer', lambda: b.__setitem__(slice(0, 1), b'zz'))
tryit('slice, shorter', lambda: b.__setitem__(slice(0, 2), b''))
tryit('slice, from a list', lambda: b.__setitem__(slice(0, 1), [1, 2]))
tryit('stepped slice, as long', lambda: b.__setitem__(slice(None, None, 2), b'qq'))
tryit('stepped slice, emptied', lambda: b.__setitem__(slice(None, None, 2), b''))
tryit('an item', lambda: b.__setitem__(0, 65))
tryit('pop', lambda: b.pop())
tryit('clear', lambda: b.clear())
tryit('insert', lambda: b.insert(0, 1))
tryit('remove', lambda: b.remove(65))
tryit('reverse', lambda: b.reverse())
tryit('extend by nothing', lambda: b.extend(b''))
tryit('made again', lambda: b.__init__(b'xyz'))
tryit('made again empty', lambda: b.__init__())
print(b, m.tobytes())

# What is wrong with what is given is said first; the size after.
c = bytearray(b'ab')
held = memoryview(c)


def gen():
    print('  gen yields')
    yield 5
    print('  gen again')
    yield 6


def times(buffer, count):
    buffer *= count


tryit('append 300', lambda: c.append(300))
tryit('insert a str', lambda: c.insert(0, 'x'))
tryit('pop from empty', lambda: bytearray().pop())
tryit('pop out of range', lambda: c.pop(5))
tryit('remove a missing value', lambda: c.remove(5))
tryit('extend with a str among ints', lambda: c.extend([1, 'x']))
tryit('extend from a generator', lambda: c.extend(gen()))
tryit('+= an int', lambda: c.__iadd__(5))
tryit('*= a str', lambda: times(c, 'x'))
tryit('*= 0', lambda: c.__imul__(0))
tryit('*= -1', lambda: c.__imul__(-1))
tryit('slice set to an int', lambda: c.__setitem__(slice(0, 1), 5))
tryit('+= itself', lambda: c.__iadd__(c))
e = bytearray()
empty_view = memoryview(e)
tryit('clear an empty one', lambda: e.clear())
tryit('*= 3 an empty one', lambda: e.__imul__(3))
tryit('make an empty one again', lambda: e.__init__(b'q'))
print(c, e)

# Releasing, views of views and slices of views, `with`, `del`.
m2 = m[1:]
tryit('release a view with a slice of it', lambda: m.release())
tryit('append with the slice', lambda: b.append(1))
m2.release()
tryit('append once released', lambda: b.append(1))
tryit('release again', lambda: m.release())
tryit('use a released view', lambda: m[0])
x = bytearray(b'xy')
mx = memoryview(x)
mx2 = memoryview(mx)
tryit('release a view with a view of it', lambda: mx.release())
tryit('append with the view of the view', lambda: x.append(1))
mx2.release()
tryit('append with none', lambda: x.append(1))
with memoryview(b) as inside:
    tryit('in with', lambda: b.append(2))
tryit('after with', lambda: b.append(2))
dropped = memoryview(b)
del dropped
tryit('after del', lambda: b.append(3))

# A view no name has is let go of at once: in an expression, an argument,
# a function's local, a loop.
print(bytes(memoryview(b)[1:4]), len(memoryview(b)), memoryview(b).tolist()[:3])
b.append(4)


def first(view):
    return view[0]


def second():
    view = memoryview(b)
    return view[1]


print(first(memoryview(b)), second())
b.append(5)
for item in memoryview(b)[:2]:
    pass
b.append(6)
walk = iter(memoryview(b))
next(walk)
tryit('while an iterator walks a view', lambda: b.append(7))
del walk
tryit('once it is gone', lambda: b.append(7))
views = [memoryview(b) for _ in range(3)]
views[0].release()
views[1].release()
tryit('one view of three left', lambda: b.append(8))
views[2].release()
tryit('none left', lambda: b.append(8))


class Box:
    pass


box = Box()
box.me = box
box.view = memoryview(b)
del box
tryit('a view in a cycle, before a collection', lambda: len(b))
gc.collect()
tryit('after it', lambda: b.append(9))

# A search holds the bytes until it runs out or is freed; a match does
# not, nor do findall, sub or search.
d = bytearray(b'aXa')
found = re.finditer(rb'a', d)
tryit('search made', lambda: d.append(1))
one = next(found)
tryit('one match', lambda: d.append(1))
del one
tryit('the match let go of', lambda: d.append(1))
next(found)
tryit('both matches', lambda: d.append(1))
tryit('no more', lambda: next(found))
tryit('run out', lambda: d.append(1))
found = re.finditer(rb'a', d)
del found
tryit('freed', lambda: d.append(2))
match = re.search(rb'X', d)
tryit('a match kept', lambda: d.append(3))
print(re.findall(rb'a', d), re.sub(rb'a', b'-', d), len(d))
d.append(4)

# A search through a view holds the view's own bytes.
v = memoryview(d)
through = re.finditer(rb'a', v)
tryit('release a view searched', lambda: v.release())
again = re.finditer(rb'X', v)
tryit('searched twice', lambda: v.release())
tryit('the bytearray', lambda: d.append(5))
list(through)
del again
tryit('release once both are done', lambda: v.release())
tryit('the bytearray after', lambda: d.append(5))

# An array, while a search holds its bytes.
a = array.array('b', [97, 98, 97])
search = re.finditer(rb'a', a)
tryit('array append', lambda: a.append(3))
tryit('array append a str', lambda: a.append('x'))
tryit('array *= 1', lambda: a.__imul__(1))
tryit('array *= 0', lambda: a.__imul__(0))
tryit('array extend by nothing', lambda: a.extend([]))
tryit('array extend from a generator', lambda: a.extend(gen()))
tryit('array extend by an array', lambda: a.extend(array.array('b', [1])))
tryit('array extend by no array', lambda: a.extend(array.array('b')))
tryit('array fromlist', lambda: a.fromlist([1]))
tryit('array fromlist with a str', lambda: a.fromlist(['x']))
tryit('array fromlist empty', lambda: a.fromlist([]))
tryit('array frombytes', lambda: a.frombytes(b'\x01'))
tryit('array frombytes empty', lambda: a.frombytes(b''))
tryit('array insert', lambda: a.insert(0, 1))
tryit('array insert a str', lambda: a.insert(0, 'x'))
tryit('array pop', lambda: a.pop())
tryit('array pop out of range', lambda: a.pop(10))
tryit('array pop a str', lambda: a.pop('x'))
tryit('array remove', lambda: a.remove(97))
tryit('array remove a missing value', lambda: a.remove(100))
tryit('array del an item', lambda: a.__delitem__(0))
tryit('array del out of range', lambda: a.__delitem__(10))
tryit('array del no slice', lambda: a.__delitem__(slice(0, 0)))
tryit('array del a stepped slice', lambda: a.__delitem__(slice(None, None, 2)))
tryit('array slice, longer', lambda: a.__setitem__(slice(0, 1), array.array('b', [1, 2])))
tryit('array slice, as long', lambda: a.__setitem__(slice(0, 1), array.array('b', [1])))
tryit('array slice, emptied', lambda: a.__setitem__(slice(0, 0), array.array('b')))
tryit('array slice, other kind', lambda: a.__setitem__(slice(0, 1), array.array('h', [1])))
tryit('array stepped slice, wrong size', lambda: a.__setitem__(slice(None, None, 2), array.array('b', [1])))
tryit('array += an array', lambda: a.__iadd__(array.array('b', [1])))
tryit('array += no array', lambda: a.__iadd__(array.array('b')))
tryit('array an item', lambda: a.__setitem__(0, 5))
tryit('array byteswap', lambda: a.byteswap())
tryit('array reverse', lambda: a.reverse())
print(a, [m.span() for m in search])
tryit('array once the search ran out', lambda: a.append(3))
z = array.array('h', [1, 2, 3, 4, 5])
del z[::-2]
print(z)
del z[3:0:-1]
print(z, z.pop(-1), z)


# A slice assigned from what is made into bytes first: making it may
# change the bytearray, and its bounds are read again for its size then.
b = bytearray(b'abc')
views = []


def cleared():
    b.clear()
    views.append(memoryview(b))
    yield 1
    yield 2
    yield 3


tryit('slice from values that take a view', lambda: b.__setitem__(slice(None), cleared()))
print(bytes(b), len(views[0]))
views[0].release()
b = bytearray(b'abcdef')


def shortened():
    del b[3:]
    yield 9


tryit('stepped slice the values shorten', lambda: b.__setitem__(slice(0, None, 2), shortened()))
print(bytes(b))


class Bound:
    reads = 0

    def __init__(self, value):
        self.value = value

    def __index__(self):
        Bound.reads += 1
        return self.value


for value in ([1, 2], bytearray(b'xy'), b'xy'):
    b = bytearray(b'abcdef')
    Bound.reads = 0
    b[Bound(1):Bound(3)] = value
    print('bounds read', type(value).__name__, Bound.reads, bytes(b))

# An array's item is compared once, and the first equal one taken out.


class Flips:
    calls = 0

    def __eq__(self, other):
        Flips.calls += 1
        return Flips.calls in (1, 3)


a = array.array('b', [1, 2])
a.remove(Flips())
print('remove', a, Flips.calls)


class Shortens:
    def __eq__(self, other):
        del a[1:]
        return False


a = array.array('b', [1, 2, 3])
tryit('remove what shortens it', lambda: a.remove(Shortens()))
print(a)

# A list's own items, whatever a class deriving from list says.


class Says(list):
    def __len__(self):
        return 0

    def __iter__(self):
        return iter([7, 7, 7])


class Counts(int):
    def __int__(self):
        return 5

    def __index__(self):
        return 5


a = array.array('b', [1])
search = re.finditer(b'.', a)
tryit('fromlist while held', lambda: a.fromlist(Says([2])))
del search
a.fromlist(Says([2, 3]))
tryit('fromlist of a bad item', lambda: a.fromlist([4, 'x']))
a.fromlist([Counts(6)])
print('fromlist', a)

# *= asks whether the size may change before it repeats anything.
b = bytearray(b'a')
m = memoryview(b)
for count in (2 ** 58, 1, 0, -1, 2 ** 63):
    tryit('*= %d while held' % count, lambda: b.__imul__(count))
m.release()
b = bytearray(b'ab')
m = memoryview(b)
tryit('*= past an index while held', lambda: b.__imul__(2 ** 62))
m.release()
b = bytearray()
m = memoryview(b)
tryit('empty *= while held', lambda: b.__imul__(2 ** 58))
m.release()

# A view is made once: making it again does nothing.
b = bytearray(b'abc')
m = memoryview(b)
tryit('view made again', lambda: m.__init__(b'xyz'))
print(bytes(m), m.obj is b)
tryit('append after', lambda: b.append(1))
m.release()
b.append(1)
print(b)

# struct.iter_unpack holds the buffer until it runs out or is freed.
b = bytearray(b'abcd')
records = struct.iter_unpack('b', b)
tryit('append while unpacked', lambda: b.append(1))
print(next(records), list(records))
b.append(1)
print(b)
b = bytearray(b'abcd')
m = memoryview(b)
records = struct.Struct('2b').iter_unpack(m)
tryit('release while unpacked', lambda: m.release())
del records
m.release()
print('released')

# A loop reads the records one at a time: the buffer is held in its body,
# and after a break while records are left.
b = bytearray(b'abc')
records = struct.iter_unpack('b', b)
for record in records:
    print(record)
    tryit('append in the loop', lambda: b.append(1))
    break
tryit('append after a break', lambda: b.append(1))
print(list(records))
b.append(1)
print(b)
b = bytearray(b'ab')
for record in struct.iter_unpack('b', b):
    tryit('append while the loop reads', lambda: b.append(1))
tryit('append after the loop', lambda: b.append(1))
print(b)

# `in` reads records until one matches, and leaves the rest held.
b = bytearray(b'abc')
records = struct.iter_unpack('b', b)
print((97,) in records)
tryit('append after in', lambda: b.append(1))
print(next(records))
print((99,) not in records)
tryit('append after not in', lambda: b.append(1))
print(list(records))
b.append(1)
b = bytearray(b'abcd')
records = struct.iter_unpack('b', b)
print((120,) in records)
tryit('append after a miss', lambda: b.append(1))
print(b, list(records))


# A buffer that keeps its own records is freed by a collection, and lets
# go of what it held.
class Keeps(bytearray):
    pass


b = bytearray(b'xyz')
k = Keeps(b'ab')
k.view = memoryview(b)
k.records = struct.iter_unpack('b', k)
del k
tryit('a buffer that keeps its records, before a collection', lambda: b.append(1))
gc.collect()
tryit('after it', lambda: b.append(1))
