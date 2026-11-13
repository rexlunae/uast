"""Format specifications, `str.format`, f-strings and `%`: what each gives
and what each refuses, in CPython's words. The tables are printed as one
line a row, the number of results and their checksum; run with `all` as
the argument to see every result."""
import sys
import zlib

EVERY = sys.argv[1:] == ["all"]


def outcome(make):
    try:
        return repr(make())
    except (ValueError, TypeError, KeyError, IndexError) as error:
        return "%s: %s" % (type(error).__name__, error)
    except Exception as error:
        return type(error).__name__


def show(label, make):
    print(label, "|", outcome(make))


def row(label, results):
    if EVERY:
        for result in results:
            print(label, result)
    else:
        print(label, len(results), zlib.crc32("\n".join(results).encode("utf-8")))


class Plain:
    pass


class Shown:
    def __str__(self):
        return "shown"


class Own:
    def __format__(self, spec):
        return "own[" + spec + "]"


class Wrong:
    def __format__(self, spec):
        return 5


class Text(str):
    pass


class Whole(int):
    pass


class Real(float):
    pass


# Every kind of value with every part of a specification.
values = [
    ("str", "s"), ("int", 12), ("negative", -12), ("bool", True), ("float", 1.5), ("None", None),
    ("list", [1]), ("tuple", (1,)), ("dict", {1: 2}), ("bytes", b"b"), ("object", Shown()),
    ("its own", Own()),
]
specs = [
    "", "s", "d", "x", "X", "o", "b", "c", "n", "e", "E", "f", "F", "g", "G", "%", "r", "z", "q",
    "5", "<5", ">5", "^5", "=5", "05", "+", "-", " ", "#", ",", "_", ".2", ",d", "_d", "_x", ",x",
    ",s", "_s", ".2d", ".2s", ".2f", "+s", "#s", "=s", "05s", "+d", "#x", "#d", "#f", ",f", "_f",
    ",e", ",%", ",c", "+c", "#c", ".2c", ",n", "_n", "_b", "_o", ",b", ",o", "5.", ".", "5,_", "5_,",
    ",,", "dd", "x<5d", "*^7", "0=5", "<05", ".2x", ".0f", "10.3", "010.3", "+.3", ".3%", "zf", "z",
    "99999999999999999999",
]
for name, value in values:
    row(name, [repr(spec) + " " + outcome(lambda: format(value, spec)) for spec in specs])

# Floats: digits, exponents, rounding, signs, grouping and zeros.
floats = [
    0.0, -0.0, 1.5, -1.5, 100.0, 12.0, 999.9, 0.0001, 0.00001234, 1234.5678, 1e16, 1e-7, 123456789.0,
    1e20, -0.0001, 2.5, 0.5, 1e100, 3.14159, 1234567.891, float("inf"), float("-inf"), float("nan"),
    9.999, 0.1, 1 / 3, 5e-324, 1.7976931348623157e308, 123456.0, 1e5, 1e6, 99999.5, 1e306, 2e306,
    -1e308,
]
float_specs = [
    "", ".0", ".1", ".2", ".3", ".6", ".10", "g", ".0g", ".1g", ".3g", "#g", "#.3g", "G", "e", ".0e",
    ".2e", "E", "f", ".0f", ".1f", ".2f", "F", "%", ".0%", ".1%", "n", ",", ",.2f", "_.2f", ",g", ",e",
    "10", "<10", "^10", "=10", "010", "+", " ", "+.2f", " .2f", "z", "z.1f", "z.0f", "+z.1f", "z.2e",
    "z.1%", "zg", "010.2f", "+010.2f", ">+10.3", ",.0f", "_", "#.0f", "#.0e", "#", "015,.2f", "#%",
    "#.0%", "015,%", "+015%", "015%", "z%", ",.1%", "z.0%",
]
for value in floats:
    row(repr(value), [repr(spec) + " " + outcome(lambda: format(value, spec)) for spec in float_specs])

# Integers: bases, prefixes, grouping in threes and in fours.
integers = [0, 1, -1, 255, -255, 1234567, 10 ** 20, -(10 ** 20), 65, 2 ** 64]
integer_specs = [
    "", "d", ",", "_", ",d", "_d", "x", "#x", "_x", "#_x", "X", "o", "#o", "_o", "b", "#b", "_b", "#_b",
    "010", "+", " ", "+d", "=+10", "<10", "^10", "010,", "10_x", "#010x", "+#x", "e", ".2f", "g", "%",
    ",.2f", "n", "c", "5c", "<5c", "08b", "#06x", "G", ".3", "z", "012_b", "030,d",
]
for value in integers:
    row(repr(value), [repr(spec) + " " + outcome(lambda: format(value, spec)) for spec in integer_specs])

# What does its own formatting, and what keeps a value that does.
show("__format__ gives no str", lambda: format(Wrong(), ""))
show("the same in a template", lambda: "{}".format(Wrong()))
show("an object and a spec", lambda: format(Plain(), "s"))
show("an object and no spec", lambda: format(Shown(), ""))
show("an exception", lambda: format(ValueError("x"), "5"))
show("a class", lambda: format(int, "5"))
show("a set", lambda: format({1}, "5"))
show("a str kept", lambda: format(Text("ab"), ">5"))
show("a str kept, as a number", lambda: format(Text("ab"), "d"))
show("an int kept", lambda: format(Whole(5), "03d"))
show("an int kept, as a string", lambda: format(Whole(5), "s"))
show("a float kept", lambda: format(Real(1.5), ".2f"))
show("a float kept, as an integer", lambda: format(Real(1.5), "d"))
show("kept, in a template", lambda: "{:>5}|{:03d}|{:.1f}".format(Text("ab"), Whole(5), Real(1.5)))
show("a character", lambda: format(65, "c"))
show("no character", lambda: format(1114112, "c"))
show("a float as a character", lambda: format(65.0, "c"))

# Replacement fields.
templates = [
    ("{}", ()), ("{0} {1}", (1,)), ("{} {}", (1,)), ("{2}", (1, 2)), ("{a}", ()), ("}", ()), ("{", ()),
    ("a}b", ()), ("{!z}", (1,)), ("{!}", (1,)), ("{!r", (1,)), ("{!rr}", (1,)), ("{!r:5}", (1,)),
    ("{!s:>5}", (1,)), ("{!a}", ("\xe9",)), ("{0!r}", ("s",)), ("{} {0}", (1,)), ("{0} {}", (1,)),
    ("{:{}}", (1, 5)), ("{:{}}", (1,)), ("{0.x}", (1,)), ("{0[0]}", ([7],)), ("{0[a]}", ({"a": 1},)),
    ("{0[a]}", ({},)), ("{0[}", ([1],)), ("{0.}", (1,)), ("{0[]}", ([1],)), ("{0[0]x}", ([1],)),
    ("{:}", (1,)), ("{{}}", ()), ("{{", ()), ("}}", ()), ("{}}", (1,)), ("{{}", (1,)), ("{ }", (1,)),
    ("{-1}", (1,)), ("{0x}", (1,)), ("{a b}", ()), ("{:d}", ("s",)), ("{:d}", (1.5,)), ("{:s}", (1,)),
    ("{:,}", ("s",)), ("{!r:d}", (1,)), ("{!x}", (1,)), ("{0!}", (1,)), ("{:{}{}}", (1, 5, "d")),
    ("{:{:{}}}", (1, 2, 3)), ("{1}{}", (1, 2)), ("{a!r}", ()), ("{0[-1]}", ({"-1": "text"},)),
    ("{0.real} {0.imag}", (3,)), ("{[1]} {[0]}", ([1, 2], [3])), ("{a{b}", ()),
    ("{0}{1}{0}", ("a", "b")), ("{:>{}}|{:<{}}|", ("r", 4, "l", 3)),
]
for template, arguments in templates:
    show(repr(template) + " " + repr(arguments), lambda: template.format(*arguments))
show("a keyword missing", lambda: "{a} {b}".format(a=1))
show("keywords", lambda: "{a} {b!r:>4}".format(a=1, b="x"))
show("format_map, missing", lambda: "{a}".format_map({}))
show("format_map", lambda: "{a}".format_map({"a": 1}))

# The same through f-strings.
show("f-string", lambda: f'{1.5:>8.2f}|{12:#06x}|{"s":^5}|{True:d}|{None}|{[1]!r:>6}')
show("f-string, nested", lambda: f"{1.5:{8}.{2}f}")
show("f-string, None and a spec", lambda: f"{None:5}")
show("f-string, a list and a spec", lambda: f"{[1]:5}")
show("f-string, a str as a number", lambda: f'{"s":d}')
show("f-string, ascii", lambda: f'{"\xe9"!a}')
show("ascii", lambda: ascii("a\xe9€\U0001f600\n"))
show("ascii of a list", lambda: ascii(["\xe9"]))

# `%`: more lenient with numbers, and with its own flags.
percents = [
    ("%d", 1.9), ("%d", -1.9), ("%s", 1), ("%r", "s"), ("%a", "\xe9"), ("%c", 65), ("%c", "a"), ("%c", 1114112),
    ("%c", -1), ("%5.2f", 1.5), ("%-5d|", 3), ("%05d", -3), ("%+d", 3), ("% d", 3), ("%x", 255),
    ("%#x", 255), ("%#o", 8), ("%X", 255), ("%e", 1234.5), ("%g", 1234.5), ("%g", 1e20), ("%G", 1e-20),
    ("%.3s", "abcdef"), ("%5s|", "ab"), ("%-5s|", "ab"), ("%%", ()), ("%d %d", (1, 2)), ("%(a)s", {"a": 1}),
    ("%(a)s", {}), ("%s %s", (1,)), ("%s", (1, 2)), ("%i", 3), ("%u", 3),
    ("%.2f%%", 99.5), ("%10.4g|", 3.14159), ("%f", float("inf")), ("%f", float("nan")), ("%.0f", 0.5),
    ("%.0f", 1.5), ("%.0f", 2.5), ("%g", 100000.0), ("%g", 1000000.0), ("%g", 0.0001), ("%g", 0.00001),
    ("%s", None), ("%5c|", 65), ("%", 1), ("%d", True), ("%s", True), ("%.1f", -0.04),
    ("%g", -0.0), ("%f", -0.0), ("%e", 0.0), ("%#g", 1.0), ("%#.3g", 1.0), ("%*d", (5, 3)), ("%-*d|", (5, 3)),
    ("%.*f", (2, 1.2345)),
]
row("%", [repr(template) + " " + repr(given) + " " + outcome(lambda: template % given) for template, given in percents])
