import sys


def add(a, b=10):
    "Adds."
    return a + b


def scan(items):
    total = 0
    for x in items:
        try:
            if x == 2:
                continue
            if x == 4:
                break
            total += x
        finally:
            print("seen", x)
    return total


print(add(1), add(1, b=2), add.__doc__)
print(scan([1, 2, 3, 4, 5]))
print(sys.argv[1:])
