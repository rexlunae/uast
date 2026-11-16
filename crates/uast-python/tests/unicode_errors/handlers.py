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
