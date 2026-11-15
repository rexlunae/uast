# A file that is open reads what the file holds when it is read: what
# another handle, or a call that writes the file, has put there since.
import atexit
import os

# Registered before tempfile is imported, so that it runs after tempfile
# has tidied up: a temporary file or directory that nothing closed is
# gone when the program ends.
unclosed = []
atexit.register(lambda: print('left behind:', [name for name in unclosed if os.path.exists(name)]))

# And a directory put where an unclosed temporary file was is not the
# temporary file's to delete.
replaced = []


def taken_over():
    for name in replaced:
        print('kept:', os.listdir(name))
        shutil.rmtree(name)


atexit.register(taken_over)

import gzip
import io
import shutil
import subprocess
import tempfile

# As pak_util.py compresses a pack: a temporary file is written by name,
# then read through the handle that made it.
t = tempfile.NamedTemporaryFile()
with open(t.name, 'wb') as f:
    f.write(b'hello world ' * 3)
print(t.read())
print(t.read())
t.seek(0)
print(t.read(5), t.tell())
with open(t.name, 'ab') as f:
    f.write(b'more')
print(t.read())
t.write(b'!')
t.flush()
with open(t.name, 'rb') as f:
    print(f.read())
print(os.path.getsize(t.name))
name = t.name
t.close()
print(os.path.exists(name))

d = tempfile.mkdtemp()
p = os.path.join(d, 'a.bin')

# One handle reads what another wrote after both were opened.
w = open(p, 'wb')
r = open(p, 'rb')
print(r.read(), r.tell())
w.write(b'abc')
w.flush()
print(r.read(), r.tell())
w.write(b'def')
w.close()
print(r.read(), r.tell())
r.seek(1)
print(r.read(2))
r.close()

# A file open to update, when another handle empties the file and writes
# less than it held: the place stays where it was, past the end.
u = open(p, 'r+b')
print(u.read())
with open(p, 'wb') as f:
    f.write(b'xy')
print(u.read(), u.tell())
u.seek(0)
print(u.read())
u.write(b'Z')
u.flush()
print(open(p, 'rb').read())
with open(p, 'ab') as f:
    f.write(b'tail')
u.write(b'!')
u.flush()
print(open(p, 'rb').read())
u.close()

# Text, read whole, by line and by iteration, as it is added to.
q = os.path.join(d, 'a.txt')
a = open(q, 'w', encoding='utf-8')
r = open(q, encoding='utf-8')
print(list(r), repr(r.read()))
a.write('one\ntwo\n')
a.flush()
print(list(r))
a.write('thr')
a.flush()
print(repr(r.readline()))
a.write('ee\nété 中\n')
a.flush()
print(repr(r.readline()), repr(r.readline()), repr(r.readline()))
a.write('last')
a.close()
print(r.readlines(), r.tell() == os.path.getsize(q))
r.seek(0)
print(len(r.read()))
r.close()

# A text file nothing has been read from yet.
n = open(q, encoding='utf-8')
with open(q, 'w', encoding='utf-8') as f:
    f.write('new text\n')
print(repr(n.read()))
n.close()

# A handle open on a file that is copied over.
src = os.path.join(d, 'src.bin')
with open(src, 'wb') as f:
    f.write(b'newer data')
h = open(p, 'rb')
h.seek(0, 2)
h.seek(3)
shutil.copyfile(src, p)
print(h.read())
h.seek(0)
print(h.read())
h.close()

# A handle that only writes goes on at the end of what others wrote.
first = open(p, 'wb')
second = open(p, 'ab')
first.write(b'1')
first.flush()
second.write(b'2')
second.flush()
first.close()
second.close()
print(open(p, 'rb').read())

# copyfileobj goes through read and write, a length at a time.
source = io.BytesIO(b'0123456789' * 5)
target = io.BytesIO()
shutil.copyfileobj(source, target, 7)
print(target.getvalue() == source.getvalue(), source.tell(), target.tell())
source = io.StringIO('text here')
target = io.StringIO()
shutil.copyfileobj(source, target)
print(target.getvalue())


class Counted:
    def __init__(self, parts):
        self.parts = list(parts)
        self.asked = []

    def read(self, length):
        self.asked.append(length)
        return self.parts.pop(0) if self.parts else b''


class Kept:
    def __init__(self):
        self.got = []

    def write(self, part):
        self.got.append(part)


c, k = Counted([b'a', b'bc', b'', b'never']), Kept()
print(shutil.copyfileobj(c, k), c.asked == [shutil.COPY_BUFSIZE] * 3, k.got)
c, k = Counted([b'a']), Kept()
shutil.copyfileobj(c, k, 0)
print(c.asked == [shutil.COPY_BUFSIZE] * 2, k.got)
c, k = Counted(['s', 't']), Kept()
shutil.copyfileobj(c, k, length=3)
print(c.asked, k.got)
c, k = Counted([b'q']), Kept()
shutil.copyfileobj(fsrc=c, fdst=k, length=-1)
print(c.asked, k.got)
for bad in (lambda: shutil.copyfileobj(5, Kept()), lambda: shutil.copyfileobj(Counted([b'a']), 5)):
    try:
        bad()
    except AttributeError as error:
        print(type(error).__name__, error)

# Between files, and into a gzip stream as pak_util.py writes one.
with open(src, 'rb') as one, open(p, 'wb') as other:
    shutil.copyfileobj(one, other)
print(open(p, 'rb').read())
out = os.path.join(d, 'z.gz')
t = tempfile.NamedTemporaryFile()
with open(t.name, 'wb') as f:
    f.write(b'pack data ' * 100)
with open(out, 'wb') as o:
    with gzip.GzipFile(filename='', mode='wb', fileobj=o, mtime=0) as z:
        shutil.copyfileobj(t, z)
t.close()
data = open(out, 'rb').read()
print(data[:10], gzip.decompress(data) == b'pack data ' * 100)

# A file is its own iterator: each step reads its next line, so what a
# loop leaves is still there to read, and what is added is found.
with open(q, 'w') as f:
    f.write('one\ntwo\nthree\nfour\n')
f = open(q)
print(repr(next(f)))
it = iter(f)
print(it is f, f.__iter__() is f, repr(next(it)), repr(f.__next__()))
for line in f:
    print(repr(line))
try:
    next(f)
except StopIteration as stop:
    print('stop', stop.args)
print(next(f, 'no more'), next(f, None))
with open(q, 'a') as more:
    more.write('five\nsix\nseven\n')
for line in f:
    print(repr(line))
    break
print(repr(f.readline()), list(f), [line for line in f])
f.seek(0)
first, second, *others = f
print(repr(first), repr(second), len(others), sorted(open(q))[0], max(open(q)), len(tuple(open(q))))
f.seek(0)
count = 0
with open(q, 'a') as more:
    for line in f:
        if count < 2:
            more.write('added %d\n' % count)
            more.flush()
        count += 1
print(count, repr(line))
f.close()
for closed in (lambda: next(f), lambda: iter(f), lambda: f.__next__(), lambda: next(f, 'default'), lambda: list(f)):
    try:
        closed()
    except ValueError as error:
        print(type(error).__name__, error)
b = open(q, 'rb')
print(next(b), [line for line in b][-1], next(b, b'end'))
b.close()

# A file refuses what it was not opened to do, with an error that is both
# an OSError and a ValueError.
for mode in ('w', 'wb', 'a', 'ab', 'x'):
    if mode == 'x':
        os.remove(q)
    w = open(q, mode)
    for name, unreadable in (('read', lambda: w.read()), ('read 1', lambda: w.read(1)), ('readline', lambda: w.readline()),
                             ('readlines', lambda: w.readlines()), ('next', lambda: next(w)), ('for', lambda: [x for x in w]),
                             ('list', lambda: list(w))):
        try:
            print(mode, name, repr(unreadable()))
        except OSError as error:
            print(mode, name, type(error).__name__, error, isinstance(error, io.UnsupportedOperation), isinstance(error, ValueError))
    print(w.readable(), w.writable())
    w.close()
with open(q, 'w') as f:
    f.write('abcdef')
for mode in ('r', 'rb'):
    r = open(q, mode)
    for name, refused in (('truncate', lambda: r.truncate()), ('truncate 2', lambda: r.truncate(2)),
                          ('write', lambda: r.write('x' if mode == 'r' else b'x')),
                          ('writelines', lambda: r.writelines(['x'] if mode == 'r' else [b'x'])),
                          ('writelines none', lambda: r.writelines([]))):
        try:
            print(mode, name, repr(refused()))
        except io.UnsupportedOperation as error:
            print(mode, name, type(error).__name__, error)
    r.close()
print(open(q).read())
try:
    open(q).write('x')
except ValueError as error:
    print('as a ValueError', error)
try:
    open(q, 'w').read()
except OSError as error:
    print('as an OSError', error, error.errno, error.args)
shutil.rmtree(d)
print(os.path.exists(d))

# A text file open to update is written where a seek put the place.
d = tempfile.mkdtemp()
p = os.path.join(d, 'a.txt')
with open(p, 'w') as f:
    f.write('abcdef')
f = open(p, 'r+')
f.seek(1)
f.write('X')
f.close()
print(open(p).read())
f = open(p, 'r+')
f.seek(2)
f.truncate()
f.close()
print(open(p).read())
f = open(p, 'r+')
f.seek(0, 2)
with open(p, 'a') as g:
    g.write('def')
f.write('')
f.flush()
print(open(p).read())
f.write('Y')
f.close()
print(open(p).read())
shutil.rmtree(d)

# No file has an empty name, whatever it is opened to do.
for mode in ('r', 'rb', 'w', 'a', 'x', 'r+'):
    try:
        open('', mode)
    except FileNotFoundError as e:
        print(mode, e, repr(e.filename), e.errno)


class Wrapped:
    def __init__(self, file):
        self.file = file

    def __iter__(self):
        return self.file


# An object whose __iter__ gives a file is gone through a line at a time
# too: what the loop leaves is still there to read.
d = tempfile.mkdtemp()
p = os.path.join(d, 'lines.txt')
with open(p, 'w') as f:
    f.write('one\ntwo\nthree\nfour\n')
f = open(p)
for line in Wrapped(f):
    print('first', repr(line))
    break
print('left', repr(f.read()))
f.seek(0)
it = iter(Wrapped(f))
print(it is f, repr(next(it)))
print([line for line in Wrapped(f) if 't' in line], repr(f.read()))
f.close()
try:
    for line in Wrapped(f):
        print('unreachable')
except ValueError as e:
    print('closed', e)
shutil.rmtree(d)

# A file opened by a relative path is the file it was opened as, wherever
# the program goes afterwards: it is read again there, and written there.
d = tempfile.mkdtemp()
before = os.getcwd()
os.makedirs(d + '/a')
os.makedirs(d + '/b')
for name, held in (('a', 'A'), ('b', 'B')):
    with open(d + '/' + name + '/data.bin', 'wb') as f:
        f.write(held.encode())
    with open(d + '/' + name + '/text.txt', 'w') as f:
        f.write(held + ' first\n' + held + ' second\n')
os.chdir(d + '/a')
f = open('data.bin', 'rb')
t = open('text.txt')
print(repr(t.readline()))
os.chdir(d + '/b')
with open(d + '/a/data.bin', 'ab') as other:
    other.write(b'+')
with open(d + '/a/text.txt', 'a') as other:
    other.write('A third\n')
print(f.read(), f.name)
print(repr(t.read()), t.name)
# After a program is run, which may have written any file.
f.seek(0)
t.seek(0)
subprocess.run(['true'])
print(f.read(), repr(t.readline()))
f.close()
t.close()
os.chdir(d + '/a')
g = open('out.txt', 'w')
u = open('data.bin', 'r+b')
h = open('log.txt', 'a+')
os.chdir(d + '/b')
g.write('x')
g.close()
u.seek(0, 2)
u.write(b'2')
u.close()
with open(d + '/a/log.txt', 'w') as other:
    other.write('one\n')
h.write('two\n')
h.seek(0)
print(repr(h.read()))
h.close()
print(sorted(os.listdir(d + '/a')), sorted(os.listdir(d + '/b')))
print(open(d + '/a/out.txt').read(), open(d + '/a/data.bin', 'rb').read(), open(d + '/b/data.bin', 'rb').read())
# By a path with `..` after a link, which the system follows before it
# goes up.
os.makedirs(d + '/real/inner')
os.symlink(d + '/real/inner', d + '/link')
with open(d + '/real/through.txt', 'w') as f:
    f.write('through the link\n')
os.chdir(d)
k = open('link/../through.txt')
os.chdir(d + '/b')
with open(d + '/link/../through.txt', 'a') as other:
    other.write('more\n')
print(repr(k.read()))
k.close()
os.chdir(before)
shutil.rmtree(d)


def left_open():
    t = tempfile.NamedTemporaryFile()
    t.write(b'never closed')
    return t.name


def left_alone():
    return tempfile.TemporaryDirectory().name


def put_in_its_place():
    t = tempfile.NamedTemporaryFile()
    os.unlink(t.name)
    os.mkdir(t.name)
    with open(os.path.join(t.name, 'kept.txt'), 'w') as f:
        f.write('kept')
    return t.name


unclosed.append(left_open())
unclosed.append(left_alone())
replaced.append(put_in_its_place())
print(len(unclosed), len(replaced))
