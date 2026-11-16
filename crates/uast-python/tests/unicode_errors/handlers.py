# The error handlers codecs has by name, called with each kind of error.
import codecs
from codecs import register_error, xmlcharrefreplace_errors
e = UnicodeEncodeError('ascii', 'a\xe9€\U0001F600b', 1, 4, 'r')
d = UnicodeDecodeError('utf-8', b'a\xff\xfeb', 1, 3, 'r')
t = UnicodeTranslateError('a\xe9b', 1, 2, 'r')
for name in ['strict', 'ignore', 'replace', 'xmlcharrefreplace', 'backslashreplace', 'namereplace']:
    h = codecs.lookup_error(name)
    for exc in (e, d, t):
        try:
            print(name, type(exc).__name__, h(exc))
        except Exception as x:
            print(name, type(exc).__name__, type(x).__name__, x)
print(xmlcharrefreplace_errors is codecs.lookup_error('xmlcharrefreplace'))


def entity(exc):
    return ('&ent;', exc.end)


register_error('htmlentityreplace', entity)
print(codecs.lookup_error('htmlentityreplace') is entity)
for call in (lambda: codecs.lookup_error('nope'), lambda: register_error('x', 3), lambda: codecs.lookup_error(3)):
    try:
        call()
    except Exception as x:
        print(type(x).__name__, x)

# A handler moves start and end into the object; the error keeps them.
for start, end in [(0, 100), (-1, 1), (5, 9), (1, 0), (-3, -1)]:
    x = UnicodeEncodeError('ascii', '\xe9a', start, end, 'r')
    print(start, end, x.start, x.end, codecs.replace_errors(x), codecs.xmlcharrefreplace_errors(x),
          codecs.backslashreplace_errors(x), codecs.ignore_errors(x), codecs.namereplace_errors(x))
    y = UnicodeDecodeError('utf-8', b'\xff\xfe', start, end, 'r')
    print(codecs.replace_errors(y), codecs.backslashreplace_errors(y), codecs.ignore_errors(y))



class Text(str):
    def __len__(self):
        return 0


print(codecs.replace_errors(UnicodeEncodeError('ascii', Text('abc'), 0, 3, 'r')))


class Items(bytes):
    def __getitem__(self, key):
        return b'!!'


print(codecs.backslashreplace_errors(UnicodeDecodeError('utf-8', Items(b'\xff\xfe'), 0, 2, 'r')))


class Chars(str):
    def __getitem__(self, key):
        return 'zz'


print(codecs.xmlcharrefreplace_errors(UnicodeEncodeError('ascii', Chars('\xe9'), 0, 1, 'r')))
