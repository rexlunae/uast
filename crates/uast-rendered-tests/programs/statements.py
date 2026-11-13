# Assignments, slices, operators and the statements the other programs leave out.
import sys

grid = [[0] * 3 for _ in range(2)]
grid[1][2] = 7
grid[0][0] += 5
grid[0][1:] = [8, 9, 10]
print(grid, grid[0][::-1], grid[0][1:-1], grid[-1][:2])
a = b = [1, 2]
a.append(3)
print(a is b, b, a[:] is a)
x, y = 1, 2
x, y = y, x
print(x, y)
del grid[0][1], grid[1][:2]
print(grid)
table = {"one": 1}
table["two"] = table["one"] + 1
table["one"] -= 1
del table["two"]
table.setdefault("three", []).append(3)
print(table, "one" in table, "two" not in table, table.get("two") is None)


class Box:
    count = 0

    def __init__(self):
        self.items = []


box = Box()
box.items += ["a"]
box.total = len(box.items)
box.total *= 10
Box.count += 1
del box.total
print(box.items, hasattr(box, "total"), Box.count, box.count)

print(7 // 2, -7 // 2, 7 % 3, -7 % 3, 2**10, 2**-1, 7 / 2, 1e3, 0x1F, 0b101, 0o17, 1_000)
print(6 & 3, 6 | 3, 6 ^ 3, ~6, 1 << 4, -16 >> 2, not 0, -(-3), +3)
print(1 if [] else 2, [] or {} or "last", 1 and 2 and 3, None is None, x is not None)
print("ab" * 2, "a" + "b", "abc"[1], "abc"[-1], "a,b".split(","), "x".join(["1", "2"]), b"by" + b"tes")
print("tab\there", 'quote"s', "back\\slash", "{braces}", repr("\x00\x7f"), "\u00e9\U0001f600", b"\x00\xff\"q")
print(repr("line\nbreak\r\0"), r"raw\n", """triple
quoted""", len("\
joined"))
print("%s is %d and %5.2f%%" % ("n", 3, 99.5), "{} {name!r:>6}".format(1, name="n"), f"{'nested ' + str(x)!s:^12}|")
print([*range(3), *"ab"], {**{"k": 1}, "j": 2}, (*[1], 2), {*[1, 1, 2]})
print(max(3, 9, 2), min([4, 1]), sum(n for n in range(5)), any(n > 3 for n in range(5)), all([]), len("four"))
print(list(zip("ab", [1, 2])), list(enumerate("ab", 1)), sorted({"b": 1, "a": 2}), list(reversed([1, 2, 3])))


def order(log, name, value):
    log.append(name)
    return value


log = []
result = order(log, "f", lambda *args, **kwargs: (args, kwargs))(
    order(log, "a", 1), *order(log, "b", [2, 3]), k=order(log, "c", 4), **order(log, "d", {"e": 5})
)
print(result, log)
log = []
print(order(log, "left", 1) < order(log, "middle", 0) < order(log, "right", 2), log)

matrix = [[r * c for c in range(3)] for r in range(3)]
print([cell for row in matrix for cell in row if cell], [[row[i] for row in matrix] for i in range(3)])
callbacks = [lambda n=n: n * 2 for n in range(3)]
late = [lambda: n for n in range(3)]
print([c() for c in callbacks], [c() for c in late])
gen = (n * n for n in range(4))
print(next(gen), list(gen), next(gen, "spent"))


class Problem(Exception):
    def __init__(self, code, text):
        super().__init__(text)
        self.code = code


def risky(n):
    try:
        if n == 0:
            raise Problem(7, "zero")
        if n == 1:
            return "one"
        if n == 2:
            raise KeyError("two") from None
        return 10 // (n - 3)
    except Problem as problem:
        return "problem %d %s" % (problem.code, problem.args)
    except ZeroDivisionError:
        return "divided"
    finally:
        print("finally", n, end="; ")


for n in range(5):
    try:
        print(risky(n))
    except KeyError as error:
        print("key", error.args, error.__cause__, error.__suppress_context__)


def generator_with_finally(log):
    try:
        yield 1
        yield 2
    finally:
        log.append("closed")


log = []
steps = generator_with_finally(log)
print(next(steps), log)
steps.close()
print(log)
for value in generator_with_finally(log):
    pass
print(log)

i = 0
while i < 3:
    i += 1
else:
    print("while else", i)
for n in []:
    pass
else:
    print("for else")
n = 10
while n:
    n -= 1
    if n == 4:
        break
    try:
        if n % 2:
            continue
    finally:
        i += 1
print(n, i)

if x > 5:
    print("big")
elif x > 1:
    print("medium")
else:
    print("small")
pass
print("out", "err", sep="-", end="!\n")
print("to stderr", file=sys.stderr)


def exits():
    try:
        sys.exit(4)
    finally:
        print("leaving")


exits()
print("never")
