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
