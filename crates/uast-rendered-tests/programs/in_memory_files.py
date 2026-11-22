"""io.StringIO and io.BytesIO: writing at the end and elsewhere, seeking
past the end, truncating, what each refuses to be given, and what each
answers once it is closed."""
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
