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


# A limit past the number of frames, either way, keeps them all.
try:
    middle('limits')
except KeyError:
    tb = sys.exc_info()[2]
    for limit in (None, 0, 1, 5, -1, -3, -4, -9):
        print(limit, [s.lineno for s in traceback.extract_tb(tb, limit)], len(traceback.format_tb(tb, limit)),
              sum(line.startswith('  File ') for line in traceback.format_exc(limit).splitlines()))

    # Two readings of one traceback are equal, frame by frame, and a frame
    # equals the tuple of its parts.
    first, second = traceback.extract_tb(tb), traceback.extract_tb(tb)
    print(first == second, first[0] == second[0], first[0] != second[1], first[0] == tuple(first[0]),
          first[0] == (first[0].filename, 0, first[0].name, first[0].line), first[0] == 'a frame')
    e = sys.exc_info()[1]
    print(traceback.TracebackException.from_exception(e) == traceback.TracebackException.from_exception(e),
          traceback.TracebackException(type(e), e, tb) == traceback.TracebackException(type(e), e, None))


# chain=False leaves out the exception another was raised from.
def shown(text):
    return ('direct cause' in text, "KeyError: 'k'" in text, text.splitlines()[-1])


try:
    try:
        {}['k']
    except KeyError as cause:
        raise ValueError('from it') from cause
except ValueError as e:
    for chain in (True, False):
        out = io.StringIO()
        traceback.print_exc(file=out, chain=chain)
        printed = io.StringIO()
        traceback.print_exception(e, file=printed, chain=chain)
        print(chain, shown(traceback.format_exc(chain=chain)), shown(out.getvalue()), shown(printed.getvalue()),
              shown(''.join(traceback.format_exception(e, chain=chain))))
