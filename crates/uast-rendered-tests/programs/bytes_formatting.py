# `%` with bytes on the left (PEP 461), and an argparse subparsers action
# whose `required` and `dest` are set after it is made.
import argparse
import contextlib
import io
import struct

print(b'%ds %dx %ds' % (6, 2, 0))
size = struct.pack("<q", 1234)
formatter = b'%ds %dx %ds' % (6, 2, len(size) - 8)
print(formatter)
print(b''.join(struct.unpack(formatter, size)))
print(b'%s and %b' % (b'one', bytearray(b'two')))
print(b'%5s|%-5s|%.2s' % (b'ab', b'cd', b'efgh'))
print(b'%c%c' % (65, b'B'))
print(b'%r %a' % ('xé', b'y'))
print(b'%05d %x %X %o %.3f %e %g %%' % (42, 255, 255, 8, 1.5, 1500.0, 0.25))
print(b'%(name)s=%(value)d' % {b'name': b'n', b'value': 3})
print(b'\xff%s\x00' % (b'\xfe',))
data = b'%d'
data %= 7
print(data)
for bad in [lambda: b'%s' % 'text', lambda: b'%d %d' % (1,), lambda: b'%d' % (1, 2),
            lambda: b'%c' % 256]:
    try:
        bad()
    except (TypeError, OverflowError) as e:
        print(type(e).__name__)

parser = argparse.ArgumentParser(prog='tool')
print(parser.add_subparsers().dest)
parser = argparse.ArgumentParser(prog='tool')
commands = parser.add_subparsers(dest='action')
commands.required = True
run = commands.add_parser('run')
run.add_argument('name')
args = parser.parse_args(['run', 'x'])
print(args.action, args.name)
commands.dest = 'command'
args = parser.parse_args(['run', 'y'])
print(args.command, args.name)
said = io.StringIO()
try:
    with contextlib.redirect_stderr(said):
        parser.parse_args([])
except SystemExit as e:
    print('exit', e.code)
print(said.getvalue().splitlines()[-1])


class Flag(int):
    pass


print(b'%c%c%c%c' % (True, Flag(66), bytearray(b'C'), b'D'))
print(b'%.0c|%3.0c' % (65, b'B'), '%.0c' % 'x')


class Never:
    def __bool__(self):
        return False


print(commands.required, commands.dest)
commands.required = Never()
args = parser.parse_args([])
print(args.command)
commands.dest = None
print(commands.dest)


class Index:
    def __index__(self):
        return 69


class Lying(bytearray):
    def __bytes__(self):
        return b'lie'


class Table:
    def __getitem__(self, key):
        if key == b'missing':
            raise LookupError('no ' + key.decode())
        return key.upper()


class TextTable:
    def __getitem__(self, key):
        return key * 2


print(b'%c|%s|%b' % (Index(), Lying(b'truth'), Lying(b'read')))
print(b'%(abc)s-%(de)s' % Table(), '%(ab)s' % TextTable())
try:
    b'%(missing)s' % Table()
except LookupError as e:
    print('LookupError', e)

import array

for bad in [lambda: b'%c' % array.array('B', [65]), lambda: '%s %s' % Table(),
            lambda: '%(key)s %s' % Table(), lambda: b'%(a)s %s' % {b'a': b'1'},
            lambda: '%s %s' % {'a': 1}]:
    try:
        print(bad())
    except TypeError as e:
        print('TypeError', e)
print('%s %(a)s' % {'a': 1}, '%s' % {'a': 1})
