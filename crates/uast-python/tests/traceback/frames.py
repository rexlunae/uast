import sys, traceback, io

def inner(n):
    return {}[n]

def middle(n):
    return inner(n)

def outer():
    try:
        middle('missing')
    except KeyError as e:
        return e, traceback.format_exc(), sys.exc_info()[2]

def lines(text):
    out = []
    for line in text.splitlines():
        line = line.strip()
        if line.startswith('File '):
            where, _, rest = line.partition(', line ')
            out.append('File line ' + rest.split(',')[0])
        elif line.startswith(('Traceback', 'KeyError', 'ValueError', 'During', 'The above')):
            out.append(line)
    return out

e, text, tb = outer()
print(lines(text))
print([s.lineno for s in traceback.extract_tb(tb)], len(traceback.format_tb(tb)))
print([s.lineno for s in traceback.extract_tb(tb, 2)], [s.lineno for s in traceback.extract_tb(tb, -1)])
print(traceback.extract_tb(tb)[0].filename == __file__, [lineno for frame, lineno in traceback.walk_tb(tb)])
print(lines(''.join(traceback.format_exception(type(e), e, tb))))
print(lines(''.join(traceback.format_exception(type(e), e, None))))
out = io.StringIO()
traceback.print_tb(tb, file=out)
print(lines(out.getvalue()))
try:
    middle('again')
except KeyError as caught:
    out = io.StringIO()
    traceback.print_exc(file=out)
    print(lines(out.getvalue()))
    out = io.StringIO()
    traceback.print_exception(caught, file=out)
    print(lines(out.getvalue()))
    print(lines(''.join(traceback.TracebackException.from_exception(caught).format())))
    print(lines(''.join(traceback.format_exception(caught))))
print(traceback.format_exc())


# Exceptions of other kinds, formatted while they are handled.
class Mine(Exception):
    pass


class Quiet(Exception):
    def __str__(self):
        return ''


def raising(kind):
    if kind == 'mine':
        raise Mine('a', 2)
    if kind == 'quiet':
        raise Quiet()
    if kind == 'suppressed':
        try:
            {}['k']
        except KeyError:
            raise ValueError('alone') from None
    if kind == 'os':
        open('/nonexistent/file')


for kind in ('mine', 'quiet', 'suppressed', 'os'):
    try:
        raising(kind)
    except Exception as e:
        shown = traceback.format_exc().splitlines()
        print(kind, shown[0], shown[-1], sum(line.startswith('  File ') for line in shown))
        print(' ', traceback.format_exception_only(e), traceback.format_exception_only(type(e), e))
        print(' ', len(traceback.format_exception(type(e), e, None)), traceback.format_exception(e)[-1:])

# Outside a handler there is nothing to show, and an exception that was
# never raised has no frames.
print(repr(traceback.format_exc()), traceback.format_exception(KeyError('never raised')))
print(traceback.format_tb(None), traceback.extract_tb(None), list(traceback.walk_tb(None)))
