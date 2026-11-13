# Loops, their else clauses, and leaving through try and finally.
def search(rows, wanted):
    for r, row in enumerate(rows):
        for c, cell in enumerate(row):
            if cell == wanted:
                found = (r, c)
                break
        else:
            continue
        break
    else:
        found = None
    return found


print(search([[1, 2], [3, 4]], 4), search([[1, 2], [3, 4]], 9))


def countdown(n):
    out = []
    while n > 0:
        n -= 1
        if n == 3:
            continue
        if n == 1:
            break
        out.append(n)
    else:
        out.append("done")
    return out


print(countdown(6), countdown(1), countdown(0))


def leave(how):
    log = []
    for n in range(4):
        try:
            try:
                if how == "break" and n == 1:
                    break
                if how == "continue" and n == 1:
                    continue
                if how == "return" and n == 2:
                    return log + ["returned"]
                if how == "raise" and n == 2:
                    raise ValueError("two")
                log.append(n)
            finally:
                log.append("inner %d" % n)
        except ValueError as error:
            log.append("caught %s" % error)
        else:
            log.append("clean %d" % n)
        finally:
            log.append("outer %d" % n)
    return log


for how in ("break", "continue", "return", "raise", "nothing"):
    print(how, leave(how))


def finally_wins():
    for n in range(3):
        try:
            return "body"
        finally:
            if n < 2:
                continue
    return "after"


print(finally_wins())


def nested_handlers():
    try:
        try:
            {}["missing"]
        except KeyError as error:
            print("first", repr(error))
            raise
    except (TypeError, KeyError) as again:
        print("again", type(again).__name__)
        try:
            raise RuntimeError("inside") from again
        except RuntimeError as inner:
            print(inner, repr(inner.__cause__))
    else:
        print("never")


nested_handlers()

total = 0
i = 0
while True:
    i += 1
    if i % 2:
        continue
    total += i
    if i >= 10:
        break
print(total, i)

x = 5
print("big" if x > 3 else "small", x and x + 1, 0 or "zero", not x, x if x else None)
print([n for n in range(10) if n % 3 == 0], {n: n * n for n in range(3)}, {n % 2 for n in range(5)})
print(1 < x <= 5, 1 < x < 3, x == 5 != 4)
assert x == 5, "x is five"
try:
    assert x == 6, "x is not six"
except AssertionError as error:
    print("assert:", error)
if (y := x * 2) > 8:
    print("walrus", y)
del y
try:
    print(y)
except NameError as error:
    print(type(error).__name__)
with open(__file__) as source:
    print(source.readline().strip())
