# How a text file's lines end: open(newline=...), reading and writing.
import codecs
import io
import os
import pathlib
import shutil
import subprocess
import sys
import tempfile

d = tempfile.mkdtemp()
p = os.path.join(d, 'mixed.txt')
raw = b'one\r\ntwo\rthree\nfour\r\n\r\nlast'
with open(p, 'wb') as f:
    f.write(raw)

# Read whole, by each way of ending lines.
for newline in (None, '', '\n', '\r', '\r\n'):
    with open(p, newline=newline) as f:
        print(repr(newline), repr(f.read()))

# Read by line. (Real Python's tell() just after a lone \r that it read
# as a line's end is a number that says so, not a place, so that one is
# left out.)
for newline in (None, '', '\n', '\r', '\r\n'):
    with open(p, newline=newline) as f:
        print(repr(newline), [line for line in f])
    with open(p, newline=newline) as f:
        print(repr(newline), f.readlines())
    with open(p, newline=newline) as f:
        lines = []
        while True:
            line = f.readline()
            if not line:
                break
            after_return = newline in (None, '') and line.startswith('two')
            lines.append((line, None if after_return else f.tell()))
        print(repr(newline), lines)

# A count of characters counts a line's ending once.
with open(p) as f:
    print([f.read(4), f.read(1), f.read(3), f.read(2), f.read(7), f.read(100)])
with open(p) as f:
    print(repr(f.read(3)), f.tell(), repr(f.read(1)), f.tell(), repr(f.read(2)), f.tell())
with open(p, newline='') as f:
    print([f.read(4), f.read(1), f.read(3), f.read(2), f.read(100)])
with open(p) as f:
    print([f.readline(3), f.readline(1), f.readline(0), f.readline(9), f.readline(-1)])
    try:
        f.readline(None)
    except TypeError as e:
        print(e)
with open(p, newline='') as f:
    print([f.readline(4), f.readline(1), f.readline(4), f.readline()])
with open(p, 'rb') as f:
    print([f.readline(4), f.readline(9), f.readline(None)])
for hint in (0, 1, 4, 5, 12, 100, -1, None):
    with open(p) as f:
        print(hint, f.readlines(hint), repr(f.readline()))
with open(p, 'rb') as f:
    print(f.readlines(6))

# The place reached is a place in the file, and seeking goes back to it.
with open(p) as f:
    f.readline()
    here = f.tell()
    second = f.readline()
    f.seek(here)
    print(here, repr(second), repr(f.readline()), repr(f.read()))
    f.seek(0)
    print(repr(f.readline()))

# The line endings met so far.
with open(p) as f:
    print(f.newlines)
    f.readline()
    print(f.newlines)
    f.read()
    print(f.newlines)
    f.seek(0)
    print(f.newlines)
for content in (b'a\nb\n', b'a\r\nb\r\n', b'a\rb\r', b'a\nb\r\n', b'a\rb\n', b'none', b''):
    q = os.path.join(d, 'kinds.txt')
    with open(q, 'wb') as f:
        f.write(content)
    with open(q) as f:
        f.read()
        universal = f.newlines
    with open(q, newline='') as f:
        f.read()
        kept = f.newlines
    with open(q, newline='\n') as f:
        f.read()
        feed = f.newlines
    print(content, repr(universal), repr(kept), repr(feed))
with open(p, 'rb') as f:
    print(hasattr(f, 'newlines'))
with open(os.path.join(d, 'w.txt'), 'w') as f:
    f.write('a\nb\r\n')
    print(f.newlines)

# Real Python decodes a file 8192 bytes at a time and has met the endings
# of what it has decoded; a \r that ends that is not one until what
# follows it is known.
def met(content, steps, newline=None):
    q = os.path.join(d, 'pieces.txt')
    with open(q, 'wb') as f:
        f.write(content)
    out = []
    with open(q, newline=newline) as f:
        for step in steps:
            if step == 'line':
                f.readline()
            elif step == 'all':
                f.read()
            elif step == 'start':
                f.seek(0)
            else:
                f.read(step)
            out.append(f.newlines)
    return out

feeds = b'a\n' * 4000
print(1, met(feeds + b'b\r\n' * 100 + b'c\r', ['line', 4000, 5000, 'all']))
print(2, met(feeds + b'x' * 191 + b'\r\nrest\r', ['line', 8191, 1, 1, 'all']))
print(3, met(feeds + b'x' * 191 + b'\r' + b'y\r\n', ['line', 8191, 1, 1, 'all']))
print(4, met(b'x' * 8191 + b'\r', [8191, 1, 'all']))
print(5, met(b'x' * 8191 + b'\r', ['all']))
print(6, met(b'x' * 8192 + b'\r\n' + b'y' * 8192 + b'\r', [1, 8192, 'line', 'line', 'all']))
print(7, met(b'x' * 9000 + b'\n' + b'y\r\n', ['line', 'all'], ''))
print(8, met(b'x\n' + b'y' * 9000 + b'\r\nz\r', [0, 1, 'start', 'line', 'line', 'line']))
print(9, met('\u00e9\n'.encode() * 3000 + b'q\r\n', ['line', 2500, 500, 'all']))
print(10, met(b'a\r\nb', [0, 'start', 'all', 'start', 1]))

# Only what was read has met them: a write, and a seek to the start or
# the end, begin again.
q = os.path.join(d, 'met.txt')
with open(q, 'w+') as f:
    f.write('a\n')
    print(repr(f.newlines))
    f.seek(0)
    print(repr(f.newlines), repr(f.read()), repr(f.newlines))
    f.write('b\r\n')
    print(repr(f.newlines))
    f.seek(0)
    f.readline()
    print(repr(f.newlines))
    f.seek(2)
    print(repr(f.newlines))
    f.readline()
    print(repr(f.newlines))
    f.seek(0, 2)
    print(repr(f.newlines))
with open(q, 'a+') as f:
    print(repr(f.newlines), repr(f.read()), repr(f.newlines))
    f.write('c\r')
    print(repr(f.newlines))
    f.seek(0)
    f.read()
    print(repr(f.newlines))
with open(q, 'r+') as f:
    f.read()
    print(repr(f.newlines))
    f.seek(2)
    print(repr(f.newlines))
    f.write('X')
    print(repr(f.newlines))
    f.seek(0)
    f.read(1)
    print(repr(f.newlines))
    f.seek(0)
    f.truncate()
    print(repr(f.newlines))
with open(q, 'wb') as f:
    f.write(b'a\r\nb\rc\nd')
with open(q) as f:
    f.read(1)
    seen = f.newlines
    f.seek(3)
    after = f.newlines
    f.reconfigure(newline='')
    print(repr(seen), repr(after), repr(f.newlines), repr(f.read()), repr(f.newlines))

# Written: \n becomes the ending asked for; nothing else is changed.
for newline in (None, '', '\n', '\r', '\r\n'):
    q = os.path.join(d, 'written.txt')
    with open(q, 'w', newline=newline) as f:
        print(f.write('a\nb\r\nc\rd'), f.write('\n'), f.tell())
        f.writelines(['x\n', 'y'])
        print('x', 'y', sep='\n', file=f)
    with open(q, 'rb') as f:
        print(repr(newline), f.read())

# Where a file open only to write has got.
for mode in ('w', 'wb', 'a', 'ab', 'x', 'xb'):
    q = os.path.join(d, 'tell-' + mode)
    if mode[0] == 'a':
        with open(q, 'wb') as f:
            f.write(b'held\r\n')
    with open(q, mode) as f:
        piece = b'one\n' if 'b' in mode else 'one\n'
        first = f.tell()
        f.write(piece)
        second = f.tell()
        f.write(piece * 2)
        print(mode, first, second, f.tell(), f.seekable())
with open(os.path.join(d, 'tell-16'), 'w', encoding='utf-16') as f:
    print(f.tell())
    f.write('ab')
    print(f.tell())
    f.write('c\n')
    print(f.tell())
with open(os.path.join(d, 'tell-a'), 'w') as f:
    f.write('abc')
    f.flush()
    with open(os.path.join(d, 'tell-a'), 'a') as other:
        print(other.tell())
        other.write('defg')
        print(other.tell())
    print(f.tell())
# A file open to append is where it was opened or last wrote, whatever
# another handle has done to the file since.
q = os.path.join(d, 'tell-idle')
with open(q, 'wb') as f:
    f.write(b'abc')
with open(q, 'a') as f:
    with open(q, 'a') as other:
        other.write('def')
    print(f.tell())
    f.write('g')
    print(f.tell())
    with open(q, 'ab') as other:
        other.write(b'hi')
    print(f.tell())
    with open(q, 'w') as other:
        pass
    print(f.tell())
    f.write('j')
    print(f.tell())
with open(q, 'ab') as f:
    print(f.tell())
    with open(q, 'ab') as other:
        other.write(b'kl')
    print(f.tell(), f.write(b'm'))
    f.flush()
    print(f.tell())

# A file open to update, read and written with its endings.
q = os.path.join(d, 'update.txt')
with open(q, 'wb') as f:
    f.write(b'ab\r\ncd\r\nef\r\n')
with open(q, 'r+') as f:
    print(repr(f.readline()), f.tell())
    f.seek(f.tell())
    f.write('XY\n')
    print(f.tell(), repr(f.read()))
with open(q, 'rb') as f:
    print(f.read())
with open(q, 'r+', newline='\r\n') as f:
    print(repr(f.readline()), f.tell())
    f.seek(f.tell())
    f.write('Q\n')
    f.seek(0)
    print(repr(f.read()))
with open(q, 'rb') as f:
    print(f.read())
with open(q, 'a+') as f:
    f.write('tail\n')
    f.seek(0)
    print(f.readlines())
with open(q, 'w+', newline='\r\n') as f:
    for n in range(3):
        f.write('line %d\n' % n)
    print(f.tell())
    f.seek(0)
    print(f.readlines())
    f.seek(0)
    f.write('LINE\n')
    f.seek(0)
    print(repr(f.read()))
with open(q, 'w+', newline='\r') as f:
    f.write('a\nb\n')
    f.seek(0)
    print(f.readlines(), f.newlines)
with open(q, 'w+') as f:
    f.write('a\r\nb\rc\n')
    f.seek(0)
    print(f.readlines(), f.newlines)

# Another handle's write is found, with its endings.
with open(p) as f:
    print(repr(f.readline()))
    with open(p, 'ab') as other:
        other.write(b'\r\nadded\r')
    print(repr(f.read()))

# Text of a class that derives from str is text.
class Derived(str):
    pass

q = os.path.join(d, 'derived.txt')
with open(q, 'w', newline=Derived('\r\n')) as f:
    print(f.write(Derived('a\n')), f.write(Derived('b')))
    f.writelines([Derived('c\n'), 'd\n'])
    f.reconfigure(newline=Derived('\r'))
    f.write(Derived('e\n'))
with open(q, 'rb') as f:
    print(f.read())
with open(q, newline=Derived('')) as f:
    print(repr(f.read()))

# What the argument may be.
for bad in ('x', '\n\r', 'crlf', 1, b'\n'):
    try:
        open(p, newline=bad)
    except (ValueError, TypeError) as e:
        print(type(e).__name__, repr(str(e)))
for bad in ('', 'x', Derived('\n'), 1):
    try:
        open(p, 'rb', newline=bad)
    except (ValueError, TypeError) as e:
        print(type(e).__name__, e)
try:
    open(p, 'rb', newline=None).close()
    print('binary with None')
except ValueError as e:
    print(e)
print(repr(open(p, 'r', -1, None, None, '').read(8)))

# Changed after the file is opened.
with open(p, 'wb') as f:
    f.write(b'a\r\nb\rc\n')
with open(p) as f:
    f.reconfigure(newline='')
    print(repr(f.read()), repr(f.newlines))
with open(p, newline='') as f:
    f.reconfigure(newline=None)
    print(repr(f.read()))
with open(p, newline='') as f:
    f.reconfigure()
    print(repr(f.read()))
with open(p, newline='') as f:
    f.reconfigure(encoding='latin-1')
    print(repr(f.read()))
with open(p, newline='') as f:
    f.reconfigure(newline='\r')
    print(f.readlines())
with open(p, 'w', newline='') as f:
    f.write('a\n')
    f.reconfigure(newline='\r\n')
    f.write('b\n')
    f.reconfigure(newline=None)
    f.write('c\n')
    f.reconfigure(newline='\r')
    f.write('d\n')
with open(p, 'rb') as f:
    print(f.read())
with open(p) as f:
    for bad in ('x', 1, b'\n'):
        try:
            f.reconfigure(newline=bad)
        except (ValueError, TypeError) as e:
            print(type(e).__name__, e)

# A reconfigure that asks for nothing else keeps the endings met; one that
# names an encoding, error handling or line endings begins again.
for asked in ({}, {'encoding': None}, {'errors': None}, {'encoding': None, 'errors': None},
              {'line_buffering': True}, {'write_through': True}, {'newline': None},
              {'newline': '\n'}, {'encoding': 'utf-8'}, {'errors': 'strict'}):
    with open(p, 'wb') as f:
        f.write(b'a\nb\r\nc')
    with open(p, 'r+') as f:
        f.read(1)
        f.seek(1)
        before = f.newlines
        f.reconfigure(**asked)
        after = f.newlines
        print(asked, before, after, repr(f.read()), f.newlines)

# Writing no lines is no write, and the endings met stay met; a line of no
# text is a write.
with open(p, 'r+') as f:
    f.read(1)
    f.writelines([])
    f.writelines(iter(()))
    print(f.newlines)
    f.writelines([''])
    print(f.newlines)
with open(p, 'r+') as f:
    f.read(1)
    f.seek(1)
    print(f.write(''), f.newlines)

# A line asked for a piece at a time.
with open(p, 'wb') as f:
    f.write(b'ab\r\ncd\re\nf')
for newline in (None, '', '\n', '\r', '\r\n'):
    for size in (1, 2, 3, 4):
        with open(p, newline=newline) as f:
            pieces = []
            while True:
                piece = f.readline(size)
                if not piece:
                    break
                pieces.append(piece)
            print(repr(newline), size, pieces)
long = 'x' * 20000 + '\r\n' + '\u20ac' * 9000 + '\n' + 'end'
with open(p, 'w', newline='', encoding='utf-8') as f:
    f.write(long)
for size in (1, 7, 4096, 30000):
    with open(p, encoding='utf-8') as f:
        pieces = []
        while True:
            piece = f.readline(size)
            if not piece:
                break
            pieces.append(piece)
        print(size, len(pieces), len(pieces[-1]), ''.join(pieces) == long.replace('\r\n', '\n'))
with open(p, 'rb') as f:
    pieces = []
    while True:
        piece = f.readline(5000)
        if not piece:
            break
        pieces.append(len(piece))
    print(pieces)

# Other ways to a text file.
with open(p, 'wb') as f:
    f.write(b'one\r\ntwo\rthree\n')
print(repr(io.open(p).read(9)))
with io.open(p, 'w', newline='\r\n') as f:
    f.write('i\no\n')
with io.open(p, newline='') as f:
    print(repr(f.read()))
with open(p, encoding='utf-8', newline=None) as f:
    print(repr(next(f)), repr(next(f)))
with open(p, encoding='latin-1') as f:
    print(repr(f.read()))
with open(p, encoding='utf-16', mode='w') as f:
    f.write('a\nb\n')
with open(p, encoding='utf-16') as f:
    print(repr(f.read()))
with open(p, 'wb') as f:
    f.write('a\r\nb\rc'.encode('utf-16'))
with open(p, encoding='utf-16') as f:
    print(repr(f.readline()), repr(f.readline()), repr(f.readline()))
with open(p, encoding='utf-16', newline='\r\n', mode='w') as f:
    f.write('a\nb\n')
with open(p, 'rb') as f:
    print(f.read())

# codecs.open leaves line endings as they are.
with open(p, 'wb') as f:
    f.write(b'a\r\nb\rc\n')
with codecs.open(p, encoding='utf-8') as f:
    print(repr(f.read()))
with codecs.open(p, encoding='utf-8') as f:
    print(f.readlines())
with codecs.open(p) as f:
    print(repr(f.read()))
with codecs.open(p, 'w', encoding='utf-8') as f:
    f.write('x\ny\r\n')
with open(p, 'rb') as f:
    print(f.read())

# A path's text.
path = pathlib.Path(p)
with open(p, 'wb') as f:
    f.write(b'a\r\nb\rc\n')
print(repr(path.read_text()))
print(repr(path.read_text(newline='')))
print(repr(path.read_text(encoding='utf-8', newline='\r')))
with path.open(newline='\r\n') as f:
    print(f.readlines())
print(path.write_text('a\nb\n', newline='\r\n'), path.read_bytes())
print(path.write_text('a\nb\n'), path.read_bytes())
with path.open('w', newline='\r') as f:
    f.write('q\n')
print(path.read_bytes())

# A temporary file.
with tempfile.NamedTemporaryFile('w+', newline='\r\n', dir=d) as f:
    f.write('t\nu\n')
    f.seek(0)
    print(f.readlines())
    with open(f.name, 'rb') as g:
        print(g.read())
with tempfile.TemporaryFile('w+', newline='', dir=d) as f:
    f.write('t\r\nu\n')
    f.seek(0)
    print(f.readlines())

# A program's output read as text has its endings made \n.
out = subprocess.run(['printf', 'a\\r\\nb\\rc\\n'], capture_output=True, text=True).stdout
print(repr(out))
child = subprocess.Popen(['printf', 'a\\r\\nb\\rc\\n'], stdout=subprocess.PIPE, text=True)
print(child.stdout.readlines(), child.wait())
child = subprocess.Popen(['printf', 'a\\r\\nb\\rc\\n'], stdout=subprocess.PIPE)
print(child.stdout.readlines(), child.wait())

# A program given a file writes it under the handle: its bytes go in as
# they are.
q = os.path.join(d, 'under.txt')
with open(q, 'w', newline='\r\n') as f:
    f.write('before\n')
    f.flush()
    subprocess.run(['printf', 'a\\nb\\r\\n\\377'], stdout=f)
    print(f.tell())
    f.write('after\n')
with open(q, 'rb') as f:
    print(f.read())
with open(q, 'w+', newline='\r') as f:
    subprocess.run(['printf', 'a\\nb\\r\\n'], stdout=f)
    f.write('c\n')
    f.seek(0)
    print(repr(f.read()))
with open(q, 'rb') as f:
    print(f.read())

# The standard streams' lines end as they are written.
print(sys.stdin.newlines, sys.stdout.newlines, sys.stderr.newlines)
sys.stdout.reconfigure(newline='\n')
print('feed')

shutil.rmtree(d)
