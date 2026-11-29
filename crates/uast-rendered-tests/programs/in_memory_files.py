"""io.StringIO and io.BytesIO: writing at the end and elsewhere, seeking
past the end, truncating, what each refuses to be given, and what each
answers once it is closed. Then copies, classes deriving from each, and
reading into buffers, with the buffered readers over a BytesIO."""
import io

def say(label, f):
    try:
        print(label, repr(f()))
    except Exception as e:
        print(label, type(e).__name__, e)

def text_cases(make, a, b, c, pad):
    def appended():
        s = make()
        n = [s.write(a), s.write(b), s.write(c)]
        return n, s.tell(), s.getvalue(), s.tell()
    say("append", appended)
    def value_between():
        s = make()
        out = []
        for piece in (a, b, c):
            s.write(piece)
            out.append(s.getvalue())
        return out
    say("getvalue between", value_between)
    def overwrite():
        s = make()
        s.write(a + b + c)
        s.seek(1)
        n = s.write(c)
        return n, s.tell(), s.getvalue(), s.read()
    say("overwrite", overwrite)
    def overwrite_past_end():
        s = make()
        s.write(a)
        s.seek(len(a) - 1)
        s.write(b + c)
        return s.getvalue(), s.tell()
    say("overwrite past end", overwrite_past_end)
    def seek_past():
        s = make()
        s.write(a)
        s.seek(len(a) + 3)
        before = s.getvalue()
        s.write(b)
        return before, s.getvalue(), s.tell()
    say("seek past and write", seek_past)
    def seek_past_no_write():
        s = make()
        s.write(a)
        s.seek(100)
        return s.read(), s.getvalue(), s.tell(), s.readline()
    say("seek past, read", seek_past_no_write)
    def read_after_append():
        s = make()
        s.write(a)
        s.write(b)
        first = s.read()
        s.seek(0)
        second = s.read(2)
        s.write(c)
        return first, second, s.getvalue(), s.tell()
    say("read after append", read_after_append)
    def write_then_append():
        s = make()
        s.write(a + b)
        s.seek(0)
        s.write(c)
        s.seek(0, 2)
        s.write(c)
        s.write(a)
        return s.getvalue(), s.tell()
    say("back to the end", write_then_append)
    def truncated():
        s = make()
        s.write(a + b + c)
        got = [s.truncate(2), s.tell(), s.getvalue()]
        s.write(c)
        got += [s.getvalue(), s.tell()]
        s.seek(1)
        got += [s.truncate(), s.getvalue()]
        s.write(a)
        got += [s.getvalue()]
        return got
    say("truncate", truncated)
    def truncate_longer():
        s = make()
        s.write(a)
        return s.truncate(10), s.getvalue(), s.tell()
    say("truncate longer", truncate_longer)
    def initial():
        s = make(a + b)
        got = [s.tell(), s.getvalue()]
        s.write(c)
        got += [s.getvalue(), s.tell()]
        s.seek(0, 2)
        s.write(c)
        got += [s.getvalue()]
        return got
    say("initial value", initial)
    def empty_writes():
        s = make()
        return s.write(a[:0]), s.getvalue(), s.write(a), s.write(a[:0]), s.getvalue(), s.tell()
    say("empty writes", empty_writes)
    def whence():
        s = make()
        s.write(a + b + c)
        return s.seek(0, 2), s.seek(0), s.seek(2), s.read(1), s.tell(), s.seek(0, 1)
    say("seek and tell", whence)
    def lines():
        s = make()
        for piece in (a, b, c):
            s.write(piece)
        s.seek(0)
        return s.readline(), s.readlines(), s.readline()
    say("lines after appends", lines)
    def closed():
        s = make()
        s.write(a)
        s.close()
        return s.write(b)
    say("write closed", closed)
    def closed_value():
        s = make()
        s.write(a)
        s.close()
        return s.getvalue()
    say("getvalue closed", closed_value)
    def many():
        s = make()
        for n in range(2000):
            s.write(a)
        total = len(s.getvalue())
        s.seek(5)
        s.write(b)
        for n in range(10):
            s.write(c)
        return total, len(s.getvalue()), s.tell(), s.getvalue()[:12]
    say("many", many)

text_cases(io.StringIO, "ab\n", "cdé\n", "xyz", "\0")
text_cases(io.BytesIO, b"ab\n", b"cd\xc3\n", b"xyz", b"\0")
for bad in (b"x", 5, None, ["a"], bytearray(b"q")):
    say("StringIO.write %s" % type(bad).__name__, lambda: io.StringIO().write(bad))
for bad in ("x", 5, None, ["a"]):
    say("BytesIO.write %s" % type(bad).__name__, lambda: io.BytesIO().write(bad))
say("BytesIO.write buffers", lambda: (lambda s: (s.write(bytearray(b"ab")), s.write(memoryview(b"cd")), s.getvalue()))(io.BytesIO()))
say("writelines", lambda: (lambda s: (s.writelines(["a\n", "b"]), s.getvalue()))(io.StringIO()))
say("writelines bad", lambda: (lambda s: (s.writelines(["a\n", 5]), s.getvalue()))(io.StringIO()))
say("print", lambda: (lambda s: (print("a", 1, file=s), print("b", end="", file=s), s.getvalue()))(io.StringIO()))
say("getbuffer", lambda: (lambda s: (s.write(b"abc"), bytes(s.getbuffer())))(io.BytesIO()))
class Shout(io.StringIO):
    def write(self, data):
        return super().write(data.upper())
say("subclass", lambda: (lambda s: (s.write("ab"), print("cd", file=s), s.getvalue()))(Shout()))
say("len of tail type", lambda: (lambda s: (s.write("ab"), s.write("c"), s.read(), s.seek(0), s.read()))(io.StringIO()))
with io.StringIO() as s:
    s.write("in with")
    kept = s.getvalue()
say("with", lambda: (kept, s.closed))
for make in (io.StringIO, io.BytesIO):
    for op in ("read", "readline", "readlines", "tell", "truncate", "getvalue", "flush", "readable", "writable", "seekable", "isatty", "close", "__iter__", "__next__", "__enter__", "fileno"):
        def closed_op():
            s = make()
            s.close()
            got = getattr(s, op)()
            return got is s if op in ("__iter__", "__enter__") else got
        say("%s closed %s" % (make.__name__, op), closed_op)
    def closed_seek():
        s = make()
        s.close()
        return s.seek(0)
    say("%s closed seek" % make.__name__, closed_seek)
    def closed_writelines():
        s = make()
        s.close()
        return s.writelines([])
    say("%s closed writelines" % make.__name__, closed_writelines)
    def closed_own():
        s = make()
        s.close()
        return s.newlines if make is io.StringIO else s.getbuffer()
    say("%s closed newlines or getbuffer" % make.__name__, closed_own)

# A copy or a pickle keeps the stream's state as CPython's does: the
# value, `newline`, the place and the program's own attributes, and the
# copy writes apart from what it was copied from.
import copy
import pickle
for nl in (None, "", "\n", "\r", "\r\n"):
    t = io.StringIO(newline=nl)
    t.write("a\r\nb\rc\n")
    for made in (copy.copy(t), pickle.loads(pickle.dumps(t))):
        state = (made.newlines, made.getvalue(), made.tell(), made.readline())
        made.seek(0)
        made.write("\n")
        print(repr(nl), repr(t.newlines), repr(state), repr(made.getvalue()), repr(t.getvalue()))
say("StringIO state", lambda: (lambda s: (s.write("x"), s.seek(1), s.__getstate__()))(io.StringIO("ab\r\ncd", newline=None)))
say("BytesIO state", lambda: (lambda b: (b.seek(2), setattr(b, "tag", 1), b.__getstate__()))(io.BytesIO(b"abc")))
say("state past the end", lambda: (lambda s: (s.seek(10), s.__getstate__(), copy.copy(s).tell()))(io.StringIO("abc")))
def copies_apart(make, a, b):
    s = make()
    s.write(a)
    c = copy.copy(s)
    c.write(b)
    s.write(a)
    return s.getvalue(), s.seek(0, 2), c.getvalue(), c.seek(0, 2)
say("StringIO copies apart", lambda: copies_apart(io.StringIO, "abc", "X"))
say("BytesIO copies apart", lambda: copies_apart(io.BytesIO, b"abc", b"X"))
for make in (io.StringIO, io.BytesIO):
    def closed_copy():
        s = make()
        s.close()
        return copy.copy(s)
    say("%s closed copy" % make.__name__, closed_copy)
say("StringIO bad state", lambda: io.StringIO().__setstate__(1))
say("StringIO short state", lambda: io.StringIO().__setstate__(("a", "\n")))
say("BytesIO bad state", lambda: io.BytesIO().__setstate__([1]))
say("BytesIO long state", lambda: (lambda b: (b.__setstate__((b"ab", 1, None, 5)), b.read()))(io.BytesIO()))


# A class deriving from a stream names its own attributes as it likes.
class Recording(io.StringIO):
    def __init__(self):
        super().__init__()
        self._tail = []
        self._value = "mine"
        self._at = -1
        self._size = 99
        self._seen = "seen"

    def write(self, data):
        self._tail.append(data)
        return super().write(data)


r = Recording()
r.write("line")
say("own attributes", lambda: (r.getvalue(), r._tail, r._value, r._at, r._size, r._seen, r.tell(), r.newlines))
r2 = copy.copy(r)
r2.write("X")
say("own attributes copied", lambda: (r.getvalue(), r2.getvalue(), r2._tail is r._tail, r2._value))
d = copy.deepcopy(r)
say("own attributes deep", lambda: (d.getvalue(), d._tail, d._tail is r._tail, d.tell()))
p = pickle.loads(pickle.dumps(Recording()))
say("own attributes pickled", lambda: (type(p).__name__, p._value, p._size, p.getvalue()))

# A state is read as CPython reads it: the place is a whole number that
# is not negative, the attributes a dict or None, and a closed stream is
# given none.
STATES = [
    ("StringIO negative place", lambda: io.StringIO().__setstate__(("ab", "\n", -1, None))),
    ("StringIO float place", lambda: io.StringIO().__setstate__(("ab", "\n", 1.0, None))),
    ("StringIO text place", lambda: io.StringIO().__setstate__(("ab", "\n", "1", None))),
    ("StringIO bool place", lambda: (lambda s: (s.__setstate__(("ab", "\n", True, None)), s.tell()))(io.StringIO())),
    ("StringIO huge place", lambda: io.StringIO().__setstate__(("ab", "\n", 2**70, None))),
    ("StringIO place past the end", lambda: (lambda s: (s.__setstate__(("ab", "\n", 9, None)), s.tell(), s.read()))(io.StringIO())),
    ("StringIO attributes a list", lambda: io.StringIO().__setstate__(("ab", "\n", 0, [1]))),
    ("StringIO value bytes", lambda: io.StringIO().__setstate__((b"ab", "\n", 0, None))),
    ("StringIO value None", lambda: (lambda s: (s.__setstate__((None, "\n", 0, None)), s.getvalue()))(io.StringIO())),
    ("StringIO bad newline", lambda: io.StringIO().__setstate__(("ab", "x", 0, None))),
    ("StringIO closed", lambda: (lambda s: (s.close(), s.__setstate__(("ab", "\n", 0, None))))(io.StringIO())),
    ("BytesIO negative place", lambda: io.BytesIO().__setstate__((b"ab", -1, None))),
    ("BytesIO float place", lambda: io.BytesIO().__setstate__((b"ab", 1.0, None))),
    ("BytesIO bool place", lambda: (lambda b: (b.__setstate__((b"ab", True, None)), b.tell()))(io.BytesIO())),
    ("BytesIO huge place", lambda: io.BytesIO().__setstate__((b"ab", 2**70, None))),
    ("BytesIO attributes an int", lambda: io.BytesIO().__setstate__((b"ab", 0, 5))),
    ("BytesIO value text", lambda: io.BytesIO().__setstate__(("ab", 0, None))),
    ("BytesIO value bytearray", lambda: (lambda b: (b.__setstate__((bytearray(b"ab"), 1, None)), b.read()))(io.BytesIO())),
    ("BytesIO closed", lambda: (lambda b: (b.close(), b.__setstate__((b"ab", 0, None))))(io.BytesIO())),
    ("BytesIO place past the end", lambda: (lambda b: (b.__setstate__((b"ab", 5, None)), b.tell(), b.read()))(io.BytesIO())),
]
for label, f in STATES:
    say(label, f)

# Where a state is refused, a StringIO is at its start and a BytesIO at
# the end of the bytes it was given.
for make, value, bad in ((io.StringIO, ("abc", "\n", -1, None), ("abc", "\n", 1.5, None)),
                         (io.BytesIO, (b"abc", -1, None), (b"abc", 1.5, None))):
    for state in (value, bad):
        s = make()
        say("%s refused state" % make.__name__, lambda: s.__setstate__(state))
        say("%s after it" % make.__name__, lambda: (s.tell(), s.getvalue(), s.read()))

# A class deriving from a stream may say anew what `closed` is. The
# stream's own methods ask what it keeps; those all streams share (a
# StringIO's `writelines`, `readlines`, `__iter__` and `isatty`, and
# both kinds' `__enter__`) ask `closed`. A program may not set it.
SHARED = ("getvalue", "read", "tell", "flush", "writelines", "readlines", "__iter__", "isatty", "__enter__", "__getstate__")
for make in (io.StringIO, io.BytesIO):
    class Says(make):
        @property
        def closed(self):
            return True
    class Hides(make):
        @property
        def closed(self):
            return False
    for kind in (Says, Hides):
        s = kind()
        if kind is Hides:
            s.close()
        for op in SHARED:
            def call():
                got = s.writelines([]) if op == "writelines" else getattr(s, op)()
                return got is s if op in ("__iter__", "__enter__") else got
            say("%s %s %s" % (make.__name__, kind.__name__, op), call)

    class Backed(make):
        def __init__(self, *given):
            self.status = "open"
            super().__init__(*given)

        @property
        def closed(self):
            return self.status == "shut"

        @closed.setter
        def closed(self, value):
            self.status = "shut" if value else "open"

    b = Backed()
    b.write("ab" if make is io.StringIO else b"ab")
    say("%s backed copy" % make.__name__, lambda: (lambda c: (c.getvalue(), c.status, c.closed, c.tell()))(copy.copy(b)))
    say("%s backed pickle" % make.__name__, lambda: (lambda c: (c.getvalue(), c.status, c.closed))(pickle.loads(pickle.dumps(b))))
    say("%s backed close" % make.__name__, lambda: (b.close(), b.status, b.closed))
    say("%s backed read" % make.__name__, lambda: b.read())
    plain = make()
    say("%s set closed" % make.__name__, lambda: setattr(plain, "closed", True))
    say("%s delete closed" % make.__name__, lambda: delattr(plain, "closed"))
    say("%s closed kept" % make.__name__, lambda: ("closed" in plain.__dict__, plain.closed))

# A StringIO writes and reads its lines through its methods, as IOBase
# does, so a class deriving from it is asked; a BytesIO's methods are its
# own and ask nothing of one.
for make, a in ((io.StringIO, "ab\ncd\n"), (io.BytesIO, b"ab\ncd\n")):
    class Asked(make):
        asked = []

        def write(self, data):
            Asked.asked.append(("write", data))
            return super().write(data)

        def readline(self, *size):
            Asked.asked.append(("readline",) + size)
            return super().readline(*size)

        def read(self, *size):
            Asked.asked.append(("read",) + size)
            return super().read(*size)

    s = Asked()
    for label, f in (
        ("writelines", lambda: s.writelines([a, a])),
        ("seek", lambda: s.seek(0)),
        ("next", lambda: next(s)),
        ("readlines", lambda: s.readlines()),
        ("seek", lambda: s.seek(0)),
        ("lines", lambda: [line for line in s]),
        ("seek", lambda: s.seek(0)),
        ("read1", lambda: s.read1(3) if make is io.BytesIO else None),
        ("readinto", lambda: (lambda b: (s.readinto(b), bytes(b)))(bytearray(2)) if make is io.BytesIO else None),
    ):
        Asked.asked = []
        say("%s %s" % (make.__name__, label), f)
        print("   asked", Asked.asked)
    for hint in (None, 0, 1, 3, 4, 6, 7, True, 2.5):
        say("%s readlines %r" % (make.__name__, hint), lambda: make(a + a).readlines(hint))

    class Kept(make):
        def close(self):
            super().close()
            return "kept"

    def kept():
        with Kept() as k:
            raise KeyError("k")
        return "went on", k.closed
    say("%s exit gives what close gives" % make.__name__, kept)
    say("%s exit" % make.__name__, lambda: make().__exit__(None, None, None))

class First(io.BytesIO):
    def read1(self, *size):
        return b"Z" * len(bytearray(*size))
say("readinto1 asks read1", lambda: (lambda b: (First(b"abc").readinto1(b), bytes(b)))(bytearray(2)))
class Index:
    def __index__(self):
        return 4
say("StringIO readlines by __index__", lambda: io.StringIO("ab\ncd\nef\n").readlines(Index()))
say("BytesIO readlines by __index__", lambda: io.BytesIO(b"ab\ncd\nef\n").readlines(Index()))
class Odd(io.StringIO):
    def readline(self, *size):
        return b"bytes"
say("StringIO lines not text", lambda: list(Odd("x")))

# `readinto` counts the buffer in bytes, refuses one that cannot be
# written to before it asks whether the stream is closed, and lets go of
# the buffer when it is done.
INTO = (
    ("BytesIO", io.BytesIO),
    ("BufferedReader", lambda d: io.BufferedReader(io.BytesIO(d))),
    ("BufferedRandom", lambda d: io.BufferedRandom(io.BytesIO(d))),
)
for label, make in INTO:
    for op in ("readinto", "readinto1"):
        def part():
            b = bytearray(5)
            n = getattr(make(b"abcdefgh"), op)(memoryview(b)[1:4])
            return n, bytes(b)
        say("%s %s part of a view" % (label, op), part)
        def more():
            b = bytearray(10)
            n = getattr(make(b"abcdefgh"), op)(b)
            b.append(33)
            return n, bytes(b)
        say("%s %s more than there is" % (label, op), more)
        say("%s %s bytes" % (label, op), lambda: getattr(make(b"ab"), op)(b"xy"))
        say("%s %s a list" % (label, op), lambda: getattr(make(b"ab"), op)([0, 0]))
        def closed_bytes():
            s = make(b"ab")
            s.close()
            return getattr(s, op)(b"xy")
        say("%s closed %s bytes" % (label, op), closed_bytes)
        def closed_kept():
            s = make(b"ab")
            s.close()
            b = bytearray(2)
            say("   refused", lambda: getattr(s, op)(b))
            b.append(1)
            return b
        say("%s closed %s, then resized" % (label, op), closed_kept)

# A buffered reader that is closed refuses what CPython's refuses, in
# its words, even with bytes it still holds.
for label, make in INTO[1:]:
    for op in ("read", "read1", "readinto", "readinto1", "peek", "readline", "seek", "tell", "readlines", "writelines", "__iter__"):
        def call():
            r = make(b"abcdef")
            r.read(1)
            r.close()
            if op in ("readinto", "readinto1"):
                b = bytearray(2)
                return getattr(r, op)(b), bytes(b)
            if op in ("read", "read1", "peek", "seek"):
                return getattr(r, op)(0 if op == "seek" else 2)
            if op == "writelines":
                return r.writelines([])
            return getattr(r, op)()
        say("%s closed %s" % (label, op), call)

# `readlines` takes its hint as each kind does.
class Static:
    @staticmethod
    def __index__():
        return 1
class Bound:
    @classmethod
    def __index__(cls):
        return 4
class NotWhole:
    def __index__(self):
        return 1.5
class Huge:
    def __index__(self):
        return 2**70
for hint in (Static(), Bound(), NotWhole(), Huge(), 2**70, -2**70):
    for make, a in ((io.StringIO, "ab\ncd\nef\n"), (io.BytesIO, b"ab\ncd\nef\n"),
                    (lambda d: io.BufferedReader(io.BytesIO(d)), b"ab\ncd\nef\n")):
        name = make.__name__ if isinstance(make, type) else "BufferedReader"
        say("%s readlines %s" % (name, type(hint).__name__ if not isinstance(hint, int) else hint), lambda: make(a).readlines(hint))

# A view in pieces is refused as one that cannot be written to, before
# the stream is asked whether it is closed.
for label, make in INTO:
    for op in ("readinto", "readinto1"):
        for shut in (False, True):
            def strided():
                s = make(b"abcdef")
                if shut:
                    s.close()
                b = bytearray(6)
                with memoryview(b)[::2] as v:
                    say("   refused", lambda: getattr(s, op)(v))
                b.append(1)
                return bytes(b)
            say("%s %s a view in pieces%s" % (label, op, ", closed" if shut else ""), strided)
