# f-strings, format specifiers and named characters.
x = 5
name = "ab"
items = [1, 2]
print(f"{x=}")
print(f"{x = }")
print(f"{ x=}")
print(f"{x=!s}")
print(f"{name=}")
print(f"{name=!s}")
print(f"{name=:>6}")
print(f"{name = !r:>8}")
print(f"{x+1=}")
print(f"{items[0]=}, {len(items) = }")
print(f"{x=:03d}|{x = :>4}|")
print(f"{name!r:>6}")
print(f"{'a' + name=}")
print(f"""{x
=}""")
width = 6
print(f"{name=:{width}}|")
print(f"{x == 5}", f"{x != 5 = }")
print("\N{LATIN SMALL LETTER A}\N{GREEK SMALL LETTER ALPHA}\N{BULLET}\N{EM DASH}\N{NO-BREAK SPACE}|")
print("\N{latin small letter e with acute}", "\N{SNOWMAN}", "\N{LINE FEED}".encode(), "\N{NULL}".encode())
print(f"\N{RIGHTWARDS ARROW} {x}")
print(r"\N{BULLET}")
print("\N{CJK UNIFIED IDEOGRAPH-4E2D}", "\N{HANGUL SYLLABLE GA}", "\N{ZERO WIDTH SPACE}".encode("utf-8"))
print("\N{LF}".encode(), "\N{NBSP}".encode(), "\N{Latin Small Letter A}")
flag = True
print(f"{flag}", f"{x == 5}", f"{x is None}", f"{not flag}", f"{x == 5:>6}", format(x == 5), "{}".format(x == 5), "{!r:>7}|{:5}|{:<5}|".format(flag, flag, None is None))
print(f"{1.0}", f"{1e20}", f"{2.5:}", f"{10**20}", f"{None}", f"{[flag]}", format(1.5), format(3), "{} {}".format(0.1, -0.0))
print("%s %d %r" % (flag, flag, flag), str(flag) + repr(flag))
print("{:5}|{:5}|{:5}|{:5}|{:5}|".format(3, 2.5, True, "s", None is None))
print(f"{3:5}|{2.5:8}|{True:5}|{'s':5}|{3:05}|{-3:5}|{True:05}|{3:5d}|{2.5:8.2f}|{True:5d}|{10**3:8,}|{1.5:08}|{7:<5}|{7:^5}|")
print(format(True, "3"), format(False, "+"), format(True, ","), format(True, "x"), format(3, "c") == "\x03")
print("%5d|%-5d|%05d|%5s|%-5s|%5.1f|%x|%c|%5r|" % (3, 3, 3, "s", "s", 2.5, 255, 65, "r"))
print("{:>5}|{:<5}|{:^5}|{:*^7}|{:=+5}|{:5.1f}|{!s:5}|{!r:5}|".format(3, 3, 3, 3, 3, 2.5, [1], 3))
import datetime
print(f"{datetime.date(2024, 1, 2)}", f"{datetime.date(2024, 1, 2):%Y}", f"{b'ab'}", f"{(1, 'a')}", f"{ {'k': 1} }")
class Shown:
    def __format__(self, spec):
        return "formatted(%s)" % spec
    def __str__(self):
        return "str"
    def __repr__(self):
        return "repr"
class Plain:
    def __str__(self):
        return "plain"
print(f"{Shown()}", f"{Shown():>3}", f"{Shown()!s}", f"{Shown()!r}", f"{Shown()=}", f"{Plain()}", f"{Plain()!s:>7}", format(Plain()), "{}".format(Plain()))

# A field of a format specifier shows its expression as one of the string does.
class Echo:
    def __format__(self, spec):
        return "<" + spec + ">"
width = 5
print(f"{Echo():{width=}}", f"{Echo():{width = }}", f"{Echo():a{width!r}b{width=:03}c}", f"{Echo():{width=!s}}")
print(f"{'x':{width}}|", f"{3.14159:{width}.{2}f}|")
