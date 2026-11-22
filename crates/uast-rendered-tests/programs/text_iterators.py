"""re.finditer gives an iterator, an in-memory file is its own iterator and
reads a line at each step, and io.StringIO keeps newlines as its `newline`
says."""
import io, re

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
