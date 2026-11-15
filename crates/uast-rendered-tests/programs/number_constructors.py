# int() and float() of text, of bytes and buffers of them, and of objects.
def shown(value):
    # Text, bytes and numbers as they are written; an object by its class.
    if type(value) in (str, bytes, bytearray, int, float, bool, list, type(None)):
        return repr(value)
    return type(value).__name__


def attempt(name, f):
    try:
        print(name, repr(f()))
    except Exception as e:
        said = str(e)
        at = said.find(' at 0x')
        if at >= 0:
            said = said[:at] + said[said.index('>', at):]
        print(name, type(e).__name__, said)
class F:
    def __float__(self): return 2.5
class I:
    def __index__(self): return 7
class S(str): pass
class B(bytes): pass
class N(float): pass
for value in (b'5', b' 12\n', b'-3', b'+4', b'1_000', b'0x1f', b'', b'x', b'1.5', b'1e3', b' inf ', b'nan', b'\xb2', bytearray(b'42'), bytearray(b'4.5'),
              memoryview(b'7'), memoryview(b'7.5'), F(), I(), S(' 8 '), S('8.5'), B(b'9'), B(b'9.5'), N(3.7), None, [1], '', ' ', '1 2', 'Infinity', '-INF', '1_0.5', '٣', '१२', '1e', '.5', '5.', '0x10', True, 10**30, 1e400, 'x' * 300):
    attempt('int   %s' % shown(value), lambda: int(value))
    attempt('float %s' % shown(value), lambda: float(value))
for value, base in ((b'ff', 16), (bytearray(b'ff'), 16), (b'0b11', 0), (b'11', 2), (b'z', 36), (S('ff'), 16), (B(b'ff'), 16), (b'8', 8), (b'', 16), (b' 1f ', 16), (b'1F', 16), (b'0x', 16), (5, 10), (2.5, 10), (None, 10), (b'1', 1), (b'1', 37), ('1', 1), (b'12', 10.0), (b'12', '10'), (b'12', True)):
    attempt('int %s base %r' % (shown(value), base), lambda: int(value, base))
attempt('view base', lambda: int(memoryview(b'ff'), 16))
attempt('int kw', lambda: int(b'12', base=5))
attempt('int kw x', lambda: int(x=5))
attempt('float many', lambda: float(1, 2))
attempt('int many', lambda: int(1, 2, 3))
attempt('float kw', lambda: float(x=1))

# A value is shown only where it is refused: reading a number runs no
# __repr__.
class Loud(bytes):
    def __repr__(self):
        raise RuntimeError('repr')


class LoudArray(bytearray):
    def __repr__(self):
        raise RuntimeError('repr')


class LoudText(str):
    def __repr__(self):
        raise RuntimeError('repr')


attempt('loud', lambda: (float(Loud(b'12')), float(LoudArray(b'1.25')), float(LoudText('2.5')), int(Loud(b'12')), int(LoudArray(b'7')), int(LoudText('8')), int(Loud(b'ff'), 16), int(LoudText('ff'), 16)))
attempt('float loud bytes', lambda: float(Loud(b'x')))
attempt('float loud bytearray', lambda: float(LoudArray(b'x')))
attempt('float loud text', lambda: float(LoudText('x')))
attempt('int loud bytes', lambda: int(Loud(b'x')))
attempt('int loud bytearray', lambda: int(LoudArray(b'x')))
attempt('int loud text', lambda: int(LoudText('x')))
attempt('int loud bytes base', lambda: int(Loud(b'x'), 16))
attempt('int loud text base', lambda: int(LoudText('x'), 16))
