"""re.finditer gives an iterator, an in-memory file is its own iterator and
reads a line at each step, and io.StringIO keeps newlines as its `newline`
says."""
import io, pickle, re

def say(label, f):
    try:
        print(label, repr(f()))
    except Exception as e:
        print(label, type(e).__name__, e)

it = re.finditer("a.", "abacad")
say("finditer next", lambda: next(it).group())
say("finditer rest", lambda: [m.group() for m in it])
say("finditer spent", lambda: list(it))
say("finditer iter is", lambda: (lambda f: iter(f) is f)(re.finditer("a", "aa")))
say("finditer compiled", lambda: (lambda f: (next(f).span(), next(f).span(), next(f, None)))(re.compile("b").finditer("abcb")))
def refused(f):
    try:
        f()
    except TypeError:
        return True
    return False
say("finditer has no len or index", lambda: (refused(lambda: len(re.finditer("a", "aa"))), refused(lambda: re.finditer("a", "aa")[0])))
say("finditer none", lambda: list(re.finditer("z", "aa")))
say("finditer empty matches", lambda: [m.span() for m in re.finditer("x*", "axb")])
say("finditer bool", lambda: bool(re.finditer("z", "aa")))
say("finditer in zip", lambda: [(n, m.group()) for n, m in zip(range(2), re.finditer(".", "abc"))])

s = io.StringIO("one\ntwo\nthree\n")
say("stringio iter is", lambda: iter(s) is s)
say("stringio next", lambda: next(s))
say("stringio then readline", lambda: s.readline())
say("stringio loop", lambda: [line for line in s])
say("stringio spent", lambda: (next(s, "end"), s.read()))
def partly():
    s = io.StringIO("a\nb\nc\n")
    for line in s:
        break
    return line, s.read()
say("stringio break", partly)
def grown():
    s = io.StringIO("a\n")
    out = []
    for line in s:
        out.append(line)
        if len(out) < 3:
            at = s.tell()
            s.seek(0, 2)
            s.write("more\n")
            s.seek(at)
    return out
say("stringio grown", grown)
b = io.BytesIO(b"x\ny\n")
say("bytesio", lambda: (iter(b) is b, next(b), b.read()))
def closed():
    s = io.StringIO("a\n")
    s.close()
    return iter(s)
say("stringio closed iter", closed)
def closed_next():
    s = io.StringIO("a\n")
    s.close()
    return next(s)
say("stringio closed next", closed_next)
def closed_midway():
    s = io.StringIO("a\nb\n")
    out = []
    for line in s:
        out.append(line)
        s.close()
    return out
say("stringio closed midway", closed_midway)
say("stringio no newline end", lambda: list(io.StringIO("a\nb")))
say("stringio empty", lambda: list(io.StringIO("")))
say("stringio enumerate", lambda: list(enumerate(io.StringIO("a\nb\n"))))
say("stringio readlines after next", lambda: (lambda s: (next(s), s.readlines()))(io.StringIO("a\nb\nc\n")))
say("bytesio lines", lambda: list(io.BytesIO(b"a\nb")))
say("stringio newline arg", lambda: list(io.StringIO("a\r\nb\rc\n", newline=None)))

# io.StringIO(newline=...)
TEXT = "a\r\nb\rc\nd"
for nl in ("\n", None, "", "\r", "\r\n"):
    say("init %r value" % (nl,), lambda: io.StringIO(TEXT, newline=nl).getvalue())
    say("init %r lines" % (nl,), lambda: list(io.StringIO(TEXT, newline=nl)))
    say("init %r readlines" % (nl,), lambda: io.StringIO(TEXT, newline=nl).readlines())
    say("init %r read" % (nl,), lambda: io.StringIO(TEXT, newline=nl).read())
    say("init %r readline 2" % (nl,), lambda: io.StringIO(TEXT, newline=nl).readline(2))
    def written():
        s = io.StringIO(newline=nl)
        n = s.write(TEXT)
        s.seek(0)
        return n, s.getvalue(), s.readlines()
    say("write %r" % (nl,), written)
    def split_write():
        s = io.StringIO(newline=nl)
        s.write("x\r")
        s.write("\ny")
        s.seek(0)
        return s.getvalue(), s.readlines()
    say("split write %r" % (nl,), split_write)
    say("tell %r" % (nl,), lambda: (lambda s: (s.readline(), s.tell()))(io.StringIO(TEXT, newline=nl)))
say("bad newline", lambda: io.StringIO("a", newline="x"))
say("bad newline type", lambda: io.StringIO("a", newline=1))
say("positional", lambda: io.StringIO("a\r\n", None).getvalue())
say("keyword initial", lambda: io.StringIO(initial_value="q\n", newline="\r\n").getvalue())
say("print into", lambda: (lambda s: (print("a", "b", file=s), print("c", end="", file=s), s.getvalue())[2])(io.StringIO(newline="\r\n")))
say("line_buffering", lambda: io.StringIO("a").line_buffering)
say("writelines", lambda: (lambda s: (s.writelines(["a\n", "b\r\n"]), s.getvalue())[1])(io.StringIO(newline=None)))

# finditer looks for each match when it is asked for it
def edited(pattern, text, change, pos=0):
    buf = bytearray(text)
    it = re.compile(pattern).finditer(buf, pos)
    first = next(it)
    change(buf)
    return first.span(), bytes(first.group()), [(m.span(), bytes(m.group())) for m in it]
def ahead(buf):
    buf[2:4] = b"xx"
def behind(buf):
    buf[0:2] = b"zz"
def high(buf):
    buf[0] = 0x41
say("finditer edited ahead", lambda: edited(b"a.", b"abacad", ahead))
say("finditer edited behind", lambda: edited(b"a.", b"abacad", behind))
say("finditer edited high bytes", lambda: edited(b"a(.)", b"\xe9a1\xe9a2\xe9a3", high, 1))
def viewed():
    buf = bytearray(b"a1a2a3")
    it = re.finditer(b"a.", memoryview(buf))
    first = next(it).span()
    buf[2:4] = b"\xff\xfe"
    return first, [(m.span(), bytes(m.group())) for m in it]
say("finditer edited view", viewed)
def left_early():
    it = re.compile("a").finditer("banana", 2)
    for m in it:
        break
    return m.start(), [m.start() for m in it], next(it, "spent")
say("finditer left early", left_early)
say("finditer window", lambda: [m.span() for m in re.compile("a").finditer("banana", 2, 4)])
say("finditer wide text", lambda: ([m.span() for m in re.finditer("é+", "aéébé")], [m.span() for m in re.finditer("", "é")]))
say("finditer through map", lambda: [m.span() for m in map(lambda m: m, re.finditer("a", "aa"))])
say("finditer unpacked", lambda: (lambda a, b: (a.start(), b.start()))(*re.finditer("a", "aa")))
say("finditer own next", lambda: (lambda it: (it.__next__().start(), it.__iter__() is it, len(tuple(it))))(re.finditer("a", "aaa")))
def delegated():
    def each():
        yield from re.finditer("b", "abba")
    return [m.start() for m in each()]
say("finditer yield from", delegated)
class Index:
    def __index__(self):
        return 1
say("finditer pos by index", lambda: [m.span() for m in re.compile("a").finditer("aaa", Index())])
say("finditer pos no index", lambda: re.compile("a").finditer("a", "x"))
say("finditer of no text", lambda: re.finditer("a", 1))
say("finditer bytes in text", lambda: re.finditer(b"a", "a"))

# a class deriving from StringIO is not asked to write what it is made of
class Refusing(io.StringIO):
    def write(self, text):
        raise RuntimeError("no writes")
say("subclass write not called", lambda: (Refusing("abc").read(), Refusing("a\r\nb", newline=None).readline()))
class Counting(io.StringIO):
    calls = 0
    def write(self, text):
        Counting.calls += 1
        return io.StringIO.write(self, text)
def counted():
    f = Counting("abc\n")
    made = Counting.calls
    f.seek(0, 2)
    return made, f.write("d"), Counting.calls, f.getvalue()
say("subclass write counted", counted)

# the line ends StringIO has met
def met(nl):
    f = io.StringIO("a\nb", newline=nl)
    seen = [f.newlines]
    f.seek(0, 2)
    for piece in ("c\rd", "e\r", "\nf", "\r\n"):
        f.write(piece)
        seen.append(f.newlines)
    return seen, f.getvalue()
for nl in (None, "", "\n", "\r", "\r\n"):
    say("newlines %r" % (nl,), lambda: [io.StringIO(text, newline=nl).newlines for text in ("abc", "a\nb", "a\rb", "a\r\nb", "a\nb\r\nc\rd", "a\r\n\rb", "a\n\r\nb")])
    say("newlines %r written" % (nl,), lambda: met(nl))
say("newlines default", lambda: (io.StringIO("a\r\nb").newlines, io.StringIO().newlines))
def kept():
    f = io.StringIO("a\r\nb", newline="")
    f.truncate(0)
    f.seek(0)
    return f.newlines, f.getvalue()
say("newlines after truncate", kept)
def closed_newlines():
    f = io.StringIO("a\r\n", newline=None)
    f.close()
    return f.newlines
say("newlines closed", closed_newlines)

# made again, a stream keeps nothing of how it was made before
def again(first, second, text="a\rb\nc"):
    f = io.StringIO("x\r\ny", newline=first)
    f.__init__(text, newline=second)
    return f.getvalue(), list(f), f.tell(), f.newlines
for first, second in (("\r\n", None), (None, "\r\n"), ("", "\n"), ("\n", ""), ("\r", "\n"), ("\r\n", "\n"), ("\r", ""), ("\r\n", "\r")):
    say("again %r %r" % (first, second), lambda: again(first, second))
def again_default():
    f = io.StringIO("x\r\ny", newline="\r\n")
    f.__init__("a\nb")
    return f.getvalue(), f.write("\n"), f.getvalue(), list(f)
say("again default", again_default)
def again_closed():
    f = io.StringIO("abc")
    f.read(2)
    f.close()
    f.__init__("def")
    return f.closed, f.tell(), f.read()
say("again closed", again_closed)
def again_bytes():
    f = io.BytesIO(b"abc")
    f.read(1)
    f.__init__(b"defg")
    return f.tell(), f.read()
say("again bytes", again_bytes)
def within():
    class At:
        def __eq__(self, other):
            return other.start() == 1
    it = re.finditer("a", "aaaa")
    return At() in it, [m.start() for m in it], None in it, None not in re.finditer("a", "a")
say("finditer within", within)

# every way of changing a buffer's bytes without resizing it is seen by
# an iterator that is part way through it
import struct
PAIRS = re.compile(b"a.")
def changed(change, view=False):
    buf = bytearray(b"abacadae")
    it = PAIRS.finditer(memoryview(buf) if view else buf)
    first = next(it)
    change(buf)
    rest = [m.span() for m in it]
    return rest, rest == [m.span() for m in PAIRS.finditer(bytes(buf), first.end())]
def item(b): b[2] = 0x7a
def piece(b): b[2:6] = b"zzzz"
def stepped(b): b[2::2] = b"zzz"
def turned(b): b.reverse()
def through_view(b): memoryview(b)[2] = 0x7a
def through_view_piece(b): memoryview(b)[2:6] = b"zzzz"
def through_part(b): memoryview(b)[2:][0:2] = b"zz"
def packed(b): struct.pack_into("BB", b, 2, 0x7a, 0x7a)
def read_into(b): io.BytesIO(b"zzzzzzzz").readinto(b)
for change in (item, piece, stepped, turned, through_view, through_view_piece, through_part, packed, read_into):
    say("changed by " + change.__name__, lambda: (changed(change), changed(change, view=True)))
def two_iterators():
    buf = bytearray(b"abacad")
    one, other = PAIRS.finditer(buf), PAIRS.finditer(buf)
    first = next(one).span(), next(other).span()
    buf[2] = 0x7a
    second = next(one).span()
    buf[4] = 0x7a
    return first, second, list(other), list(one)
say("changed under two iterators", two_iterators)
def many():
    buf = bytearray(b"ab" * 500)
    found = list(PAIRS.finditer(buf))
    return len(found), found[-1].span(), bytes(found[250].group())
say("finditer unchanged buffer", many)

# the bounds of a search are made whole numbers before its subject is read
class Edits:
    def __init__(self, buf, new, value):
        self.buf, self.new, self.value = buf, new, value
    def __index__(self):
        self.buf[:] = self.new
        return self.value
def bounded(method, new, value, *more):
    buf = bytearray(b"aa")
    found = getattr(re.compile(b"a"), method)(buf, Edits(buf, new, value), *more)
    if method == "finditer":
        return [m.span() for m in found]
    return found.span() if hasattr(found, "span") else found
for method in ("search", "match", "fullmatch", "findall", "finditer"):
    say("bound edits, " + method, lambda: bounded(method, b"xxxa", 3))
say("bound before subject", lambda: re.compile("a").search(1, "x"))
say("bound before kind", lambda: re.compile("a").finditer(b"a", 0, "x"))

# a class deriving from str is written as the text it is, and asked nothing
class Loud(str):
    def refuse(self, *a):
        raise RuntimeError("asked")
    count = replace = find = __contains__ = __add__ = __radd__ = __getitem__ = __eq__ = refuse
    def __len__(self):
        return 99
    def __str__(self):
        return "other"
    __hash__ = str.__hash__
for nl in ("\n", None, "", "\r", "\r\n"):
    def written():
        f = io.StringIO("ab", newline=nl)
        f.seek(1)
        n = f.write(Loud("x\ny\r\n"))
        return n, f.getvalue(), f.newlines, type(f.getvalue()).__name__
    say("subclass text %r" % (nl,), written)
    say("subclass initial %r" % (nl,), lambda: (lambda f: (f.getvalue(), f.newlines, type(f.read()).__name__))(io.StringIO(Loud("p\r\nq"), newline=nl)))
say("subclass newline", lambda: io.StringIO("a\nb", newline=Loud("\r\n")).getvalue())
say("subclass writelines", lambda: (lambda f: (f.writelines([Loud("a\n"), "b"]), f.getvalue())[1])(io.StringIO()))
say("write bytes", lambda: io.StringIO().write(b"a"))
say("write none", lambda: io.StringIO().write(None))

# text that says it is empty is still the text it is
class Quiet(str):
    def __len__(self):
        return 0
say("falsy initial", lambda: (lambda f: (f.getvalue(), f.read()))(io.StringIO(Quiet("abc"))))
say("falsy initial newline", lambda: io.StringIO(Quiet("a\r\nb"), newline=None).getvalue())

# a stream class with a helper of its own is no part of how text is written
class Helped(io.StringIO):
    def _plain(self, data):
        return "replacement"
for nl in ("\n", None):
    say("stream helper %r" % (nl,), lambda: (lambda f: (f.write(Loud("abc")), f.getvalue()))(Helped(newline=nl)))
    say("stream helper initial %r" % (nl,), lambda: Helped(Loud("abc"), newline=nl).getvalue())

# a stream subclass may use `_kind` for itself; what it writes stays text
class Kinded(io.StringIO):
    _kind = "log"
class ShortLen(str):
    def __len__(self):
        return 0
def kinded():
    f = Kinded("12345")
    n = f.write(ShortLen("ab"))
    return n, f.tell(), f.getvalue()
say("stream with its own _kind", kinded)

# a bytearray subclass keeps what it keeps under the names it uses
class Tagged(bytearray):
    def __init__(self, *given):
        super().__init__(*given)
        self._changes = ["made"]
def tagged():
    t = Tagged(b"aab")
    t[0] = 98
    scan = re.finditer(b"a", t)
    t[1] = 99
    return t._changes, bytes(t), [m.span() for m in scan]
say("bytearray subclass keeps its own _changes", tagged)
say("bytearray subclass saved", lambda: (lambda back: (type(back).__name__, bytes(back), back._changes))(pickle.loads(pickle.dumps(Tagged(b"ab")))))
class Counted(bytearray):
    def __init__(self, *given):
        super().__init__(*given)
        self._changes = "x"
say("bytearray subclass with a text _changes written to", lambda: (lambda t: (t.__setitem__(0, 66), bytes(t), t._changes)[1:])(Counted(b"ab")))
