# What Chromium's generate steps need of the library: iter() with a
# sentinel (ANGLE's program version hash), functions and methods told
# apart from built-ins as ply's yacc tells them, string.Template given a
# mapping of None with keywords (devtools' code generator), and the
# UTF-16 and UTF-32 codecs (grit's resource writers).
import codecs
import io
import string
import tempfile
import os
import types

chunks = io.StringIO('abcdefghij')
print(list(iter(lambda: chunks.read(4), '')))
numbers = [9, 3, 2, 1]
print(list(iter(numbers.pop, 9)))
try:
    iter(5, 0)
except TypeError as e:
    print('TypeError', e)


class Parser(object):
    tokens = ['A']

    def __init__(self):
        self.helper = os.getcwd
        self.size = len

    def p_rule(self, p):
        'rule : A'

    def p_error(self, p):
        pass


parser = Parser()
for name in sorted(dir(parser)):
    value = getattr(parser, name)
    if isinstance(value, types.MethodType):
        print('method', name, value.__func__.__code__.co_argcount, value.__doc__)
    elif isinstance(value, types.FunctionType):
        print('function', name, value.__code__.co_argcount)
    elif isinstance(value, types.BuiltinFunctionType) and not name.startswith('__'):
        print('built-in', name)


def p_top(p):
    'top : rule'


print(isinstance(p_top, types.FunctionType), p_top.__code__.co_argcount, p_top.__doc__)

template = string.Template('$a and ${b}, $$')
print(template.substitute(None, a='one', b='two'))
print(template.substitute({'a': 'x', 'b': 'y'}, b='kw'))
print(template.substitute(a=1, b=2))
print(template.safe_substitute({'b': 'map'}, a='kw'))
for substitute in [template.substitute, template.safe_substitute]:
    try:
        substitute(None, a='only')
    except TypeError:
        print('TypeError')

for encoding in ['utf_16', 'utf-16-le', 'UTF-16BE', 'utf_32', 'utf-32-be', 'utf-8-sig']:
    data = 'hé\U0001f600'.encode(encoding)
    print(encoding, data, data.decode(encoding), codecs.lookup(encoding).name)
print(b'\xfe\xff\x00h\x00i'.decode('utf-16'), b'h\x00i\x00'.decode('utf-16'))
for bad in [b'h\x00i', b'\x00\xd8a\x00', b'\x00\xdc']:
    try:
        bad.decode('utf-16-le')
    except UnicodeDecodeError as e:
        print('UnicodeDecodeError', e)
    print(bad.decode('utf-16-le', 'replace'), bad.decode('utf-16-le', 'ignore'))

stream = io.BytesIO()
writer = codecs.getwriter('utf_16')(stream)
writer.write('ab')
writer.write('c')
print(stream.getvalue(), stream.getvalue().decode('utf-16'))
with tempfile.TemporaryDirectory() as directory:
    path = os.path.join(directory, 'wide.txt')
    with open(path, 'w', encoding='utf-16') as f:
        f.write('one ')
        f.write('two')
    with open(path, 'rb') as f:
        print(f.read())
    with open(path, encoding='utf-16') as f:
        print(f.read())
    for start in [b'\xff\xfea\x00b\x00', b'\xfe\xff\x00a\x00b']:
        with open(path, 'wb') as f:
            f.write(start)
        with open(path, encoding='utf-16') as f:
            first = f.read(1)
            place = f.tell()
            # CPython's place in a big-endian file is an opaque cookie.
            print(first, place if start[0] == 0xff else 'cookie')
            rest = f.read()
            print(rest, f.tell() if start[0] == 0xff else 'cookie')
            f.seek(place)
            print(f.read())
    with open(path, 'wb') as f:
        f.write(b'\xff\xfea\x00')
    with open(path, 'a', encoding='utf-16') as f:
        f.write('b')
        f.write('c')
    with open(path, 'rb') as f:
        print(f.read())


calls = []


def finishing():
    calls.append(1)
    if len(calls) > 1:
        raise StopIteration
    return 'x'


finished = iter(finishing, None)
print(list(finished), list(finished), len(calls))

for encoding, text in [('utf-32', 'ab'), ('utf_16', 'h\U0001f600i'), ('utf-16-be', 'xy'),
                       ('utf-8', 'é\U0001f600z'), ('utf-8-sig', 'sig')]:
    data = text.encode(encoding)
    if encoding == 'utf-16-be':
        data = codecs.BOM_UTF16_BE + text.encode('utf-16-be')
        encoding = 'utf-16'
    reader = codecs.lookup(encoding).streamreader(io.BytesIO(data))
    print(encoding, repr(reader.read(1)), repr(reader.read()))
    reader = codecs.getreader(encoding)(io.BytesIO(data))
    print(repr(reader.read(3, 1)), repr(reader.read(-1, 1)), repr(reader.read()))

# Places in marked files: the mark is counted once, before the first
# character, and every place tell gives seeks back to where it was.
with tempfile.TemporaryDirectory() as directory:
    path = os.path.join(directory, 'places.txt')
    for encoding, start in [('utf-16', b''), ('utf-32', b''), ('utf-8-sig', b''),
                            ('utf-16', codecs.BOM_UTF16_BE), ('utf-32', codecs.BOM_UTF32_BE)]:
        for text in ['abcd', 'a\U0001f600cd']:
            if start:
                data = start + text.encode(encoding + '-be')
            else:
                data = text.encode(encoding)
            with open(path, 'wb') as f:
                f.write(data)
            with open(path, encoding=encoding) as f:
                places = [f.tell()]
                for _ in range(4):
                    f.read(1)
                    places.append(f.tell())
                back = []
                for place in places:
                    f.seek(place)
                    back.append(f.read())
            # CPython's places in a big-endian marked file are opaque cookies.
            print(encoding, start, places if not start else '', back)
            # (CPython writes a big-endian marked file little-endian.)
            if text != 'abcd' or start:
                continue
            # Read, go back to the place reached, and write over what follows.
            with open(path, 'r+', encoding=encoding) as f:
                f.read(1)
                f.seek(f.tell())
                f.write('X')
                f.seek(0)
                f.write('Y')
            with open(path, 'rb') as f:
                written = f.read()
            print(written, written.decode(encoding))
    with open(path, 'wb') as f:
        f.write(b'')
    with open(path, encoding='utf-16') as f:
        print(repr(f.read()), f.tell(), f.seek(0))
# Files read as UTF-16 or UTF-32 must say their byte order; read as
# UTF-8 with a mark, they need not have one.
for encoding, data in [('utf-16', b'a\x00b\x00'), ('utf-32', b'a\x00\x00\x00'),
                       ('utf-16', b'a'), ('utf-8-sig', b'ab')]:
    with tempfile.TemporaryDirectory() as directory:
        path = os.path.join(directory, 'unmarked.txt')
        with open(path, 'wb') as f:
            f.write(data)
        try:
            with open(path, encoding=encoding) as f:
                print(repr(f.read()), f.tell())
        except UnicodeDecodeError as e:
            print('UnicodeDecodeError', e)

# Stream readers: a size alone is a count of characters, seeking starts
# again (looking for the mark), and a big-endian mark is followed.
print([codecs.getreader('utf-8')(io.BytesIO('éabé'.encode())).read(3)])
for encoding, data in [('utf-16', 'ab'.encode('utf-16')), ('utf-8', b'abc'),
                       ('utf-16', codecs.BOM_UTF16_BE + 'xy'.encode('utf-16-be'))]:
    reader = codecs.getreader(encoding)(io.BytesIO(data))
    print(repr(reader.read(-1, 1)), end=' ')
    reader.seek(0)
    print(repr(reader.read()))
print(repr(codecs.getreader('utf-16')(io.BytesIO(b'\xfe\xff\xd8\x00\xdc\xd8')).read()))
print(repr(codecs.getreader('utf-16')(io.BytesIO(b'\xfe\xff\xd8\x00\xdc\xd8\x00a')).read(1)))

# Empty files and files holding only a mark: places, and writes at the
# start, which begin the file with the mark even when they write nothing.
with tempfile.TemporaryDirectory() as directory:
    path = os.path.join(directory, 'empty.txt')
    for encoding in ['utf-16', 'utf-32', 'utf-8-sig']:
        for data in [b'', ''.encode(encoding)]:
            with open(path, 'wb') as f:
                f.write(data)
            with open(path, encoding=encoding) as f:
                before = f.tell()
                text = f.read()
                after = f.tell()
                print(encoding, data, before, repr(text), after, f.seek(0), f.tell())
            with open(path, 'r+', encoding=encoding) as f:
                f.write('')
            with open(path, 'rb') as f:
                emptied = f.read()
            with open(path, 'r+', encoding=encoding) as f:
                f.read()
                f.seek(f.tell())
                f.write('Z')
            with open(path, 'rb') as f:
                print(' ', emptied, f.read())
    for data in [b'\xff\xfea\x00b\x00', b'\xef\xbb\xbfab']:
        encoding = 'utf-16' if data[0] == 0xff else 'utf-8-sig'
        with open(path, 'wb') as f:
            f.write(data)
        with open(path, 'r+', encoding=encoding) as f:
            f.write('')
        with open(path, 'rb') as f:
            print(f.read(), end=' ')
        with open(path, 'r+', encoding=encoding) as f:
            f.write('Q')
        with open(path, 'rb') as f:
            print(f.read())

# A mark-only file's places after the mark, and a truncate there keeping it.
with tempfile.TemporaryDirectory() as directory:
    path = os.path.join(directory, 'mark.txt')
    with open(path, 'wb') as f:
        f.write(b'\xff\xfe')
    with open(path, encoding='utf-16') as f:
        print(f.read(0), f.tell(), f.seek(2), f.tell(), f.seek(0, 2), f.tell(),
              f.seek(0), f.tell(), repr(f.readline()), f.tell())
    with open(path, 'wb') as f:
        f.write(b'')
    with open(path, 'r+', encoding='utf-16') as f:
        f.write('')
        print(f.tell(), f.truncate(), f.tell())
    with open(path, 'rb') as f:
        print(f.read())
