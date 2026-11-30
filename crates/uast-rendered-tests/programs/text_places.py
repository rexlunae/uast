"""str.find, rfind, index, rindex, count, startswith and endswith between
two places of a string: every pair of bounds, in text of one, two and four
bytes a character."""
def say(label, f):
    try:
        print(label, repr(f()))
    except Exception as e:
        print(label, type(e).__name__, e)

TEXTS = ("abcabcabc", "", "aaa", "héllo wörld héllo", "\U0001F600a\U0001F600b\U0001F600", "x" * 40 + "é" + "y" * 40 + "x")
NEEDLES = ("a", "bc", "", "x", "é", "\U0001F600", "llo", "abcabcabcabc")
BOUNDS = [(), (0,), (1,), (3,), (-1,), (-3,), (100,), (-100,), (None,), (2, 5), (5, 2), (0, 0), (3, 3), (None, 4), (None, None), (1, None), (-4, -1), (0, 100), (9,), (9, 9), (10,), (10, 20), (41, 42), (40, 82), (81,), (82,), (83,)]
for t in TEXTS:
    for n in NEEDLES:
        rows = []
        for b in BOUNDS:
            row = []
            for method in ("find", "rfind", "count", "startswith", "endswith"):
                try:
                    row.append(getattr(t, method)(n, *b))
                except Exception as e:
                    row.append(type(e).__name__)
            for method in ("index", "rindex"):
                try:
                    row.append(getattr(t, method)(n, *b))
                except Exception as e:
                    row.append(type(e).__name__ + ":" + str(e))
            rows.append(row)
        print(ascii(t[:12]), ascii(n[:6]), rows)
say("find float", lambda: "abc".find("b", 1.0))
say("find str bound", lambda: "abc".find("b", "1"))
say("find no args", lambda: "abc".find())
say("find int needle", lambda: "abc".find(1))
say("find keyword", lambda: "abc".find("b", start=1))
say("find 4 args", lambda: "abc".find("b", 0, 3, 4))
say("count float", lambda: "abc".count("b", 1.5))
say("count int needle", lambda: "abc".count(1))
say("startswith tuple", lambda: ("abcdef".startswith(("x", "cd"), 2), "abcdef".startswith(("x", "cd"), 3), "abcdef".endswith(("x", "cd"), 0, 4), "abcdef".startswith((), 0)))
say("startswith bad", lambda: "abc".startswith(1))
say("startswith bad tuple", lambda: "abc".startswith(("a", 1)))
say("startswith bad tuple late", lambda: "abc".startswith(("z", 1)))
say("startswith float", lambda: "abc".startswith("a", 0.0))
class Ix:
    def __index__(self): return 1
say("index objects", lambda: ("abcabc".find("b", Ix()), "abcabc".count("b", Ix(), Ix()), "abcabc".startswith("b", Ix()), "abcabc".rfind("c", Ix(), 100)))
big = "x" * 100 + "é" * 100 + "needle" + "y" * 100
say("big", lambda: (big.find("needle"), big.find("needle", 150), big.find("needle", 201), big.rfind("needle", 0, 206), big.rfind("needle", 0, 205), big.count("é", 150), big.count("y", -50), big.startswith("needle", 200), big.endswith("needle", 0, 206), big.index("y", 250)))
say("huge bounds", lambda: ("abc".find("c", -10**30), "abc".find("c", 0, 10**30), "abc".count("", 10**30), "abc".startswith("", 10**30), "abc".startswith("", 3), "abc".startswith("", 4), "abc".find("", 3), "abc".find("", 4), "abc".count("", 3), "abc".count("", 4), "".find("", 0), "".find("", 1), "".startswith("", 1), "".count("", 1)))

# A pattern run from a place of the text, and where its matches lie.
import re
word = re.compile(r"(\w+)(-)?")
for text in ("ab cd-ef", "é ab cd-ef ñandú", "x" * 40 + " é " + "y" * 40 + " zz-"):
    rows = []
    for bounds in ((), (0,), (1,), (3,), (-5,), (100,), (0, 4), (2, 2), (5, 2), (3, 100), (-3, -1), (len(text),), (len(text) - 2, len(text) + 2)):
        row = [bounds]
        for name in ("match", "search", "fullmatch"):
            m = getattr(word, name)(text, *bounds)
            row.append(m and (m.group(), m.span(), m.start(1), m.end(1), m.span(2), m.pos, m.endpos))
        row.append(word.findall(text, *bounds))
        row.append([(m.start(), m.end(), m.pos, m.endpos) for m in word.finditer(text, *bounds)])
        rows.append(row)
    print(ascii(text[:10]), rows)
def lexed(text):
    out, pos = [], 0
    token = re.compile(r"(?P<space>\s+)|(?P<word>\w+)|(?P<other>.)")
    while pos < len(text):
        m = token.match(text, pos)
        if m.lastgroup != "space":
            out.append((m.lastgroup, m.group(), m.start(), m.end()))
        pos = m.end()
    return out
say("lexed", lambda: lexed("añb = çé(1); // ü\n" * 3))
say("lexed long", lambda: lexed("x" * 50 + " é+" + "y" * 50)[-3:])
say("keywords", lambda: (word.match(string="ab cd", pos=3).span(), word.search("ab cd", endpos=1).span(), word.match("ab cd", pos=1, endpos=2).group()))
say("bad pos", lambda: word.match("ab", "1"))
say("float pos", lambda: word.match("ab", 1.0))
say("index pos", lambda: word.match("abc", Ix()).span())
say("huge pos", lambda: (word.match("abc", 10**30), word.search("abc", -10**30).span(), word.search("abc", 0, 10**30).span()))
data = re.compile(rb"(\w+)(-)?")
say("bytes", lambda: [(m.group(), m.span(), m.pos, m.endpos) for m in data.finditer(b"\xe9 ab cd-\xff\xfe ef", 1, 12)])
say("bytes match", lambda: (data.match(b"\xff\xff ab-", 3).span(2), data.search(b"\xff\xff ab-", 1).start(), data.match(bytearray(b"\xff\xff ab-"), 3).end()))

# Bytes are searched by byte: the bounds are read before what is sought,
# which is a buffer or one byte as a whole number.
DATA = (b"abcabc", b"", b"\xe9a\xe9b\xff", bytearray(b"xxaxx"), b"aaaa")
SOUGHT = (b"a", b"bc", b"", 97, 0xe9, memoryview(b"ab"), bytearray(b"c"), b"aa")
BYTE_BOUNDS = [(), (1,), (-1,), (-3,), (100,), (None,), (2, 5), (5, 2), (3, 3), (None, 4), (-4, -1), (4,), (5,), (6,), (7,), (Ix(), Ix())]
for d in DATA:
    for n in SOUGHT:
        rows = []
        for b in BYTE_BOUNDS:
            row = []
            for method in ("find", "rfind", "count", "index", "rindex"):
                try:
                    row.append(getattr(d, method)(n, *b))
                except Exception as e:
                    row.append(type(e).__name__ + ":" + str(e))
            rows.append(row)
        print(bytes(d[:6]), bytes(n) if isinstance(n, memoryview) else n, rows)
say("bytes keyword", lambda: b"abc".find(b"b", start=1))
say("bytes str sought", lambda: b"abc".find("b"))
say("bytes str sought, bad bound", lambda: b"abc".find("b", "1"))
say("bytes float bound", lambda: b"abc".count(b"b", 1.0))
say("bytes byte too big", lambda: b"abc".find(256))
say("bytes byte below", lambda: b"abc".rfind(-1))
say("bytes no args", lambda: b"abc".find())
say("bytes 4 args", lambda: b"abc".index(b"a", 0, 1, 2))
say("bytes index miss", lambda: (b"abc".index(b"z")))
say("bytes rindex miss", lambda: b"abc".rindex(b"z", 1))
say("bytes huge", lambda: (b"abc".find(b"c", -10**30), b"abc".find(b"c", 0, 10**30), b"abc".count(b"", 10**30), b"abc".find(b"", 3), b"abc".find(b"", 4), b"abc".count(b"", 3), b"abc".count(b"", 4)))
say("bytes bools", lambda: (b"\x01\x00".find(True), b"\x01\x00".find(False)))
say("bytes overlapping", lambda: (b"aaaa".count(b"aa"), b"aaaaa".count(b"aa", 1)))
large = b"x" * 100 + b"\xe9" * 100 + b"needle" + b"y" * 100
say("bytes large", lambda: (large.find(b"needle"), large.find(b"needle", 150), large.rfind(b"needle", 0, 206), large.count(b"\xe9", 150), large.index(b"y", 250)))
