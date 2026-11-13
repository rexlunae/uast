# Parameters, closures, generators, decorators and recursion.
import functools


def describe(a, b=2, *rest, key=None, **more):
    return (a, b, rest, key, sorted(more.items()))


print(describe(1))
print(describe(1, 3, 4, 5, key="k", z=1, y=2))
print(describe(*[1, 2, 3], **{"key": "spread", "w": 0}))
try:
    describe()
except TypeError as error:
    print(type(error).__name__)


def counter(start=0):
    count = start

    def bump(by=1):
        nonlocal count
        count += by
        return count

    return bump


bump = counter(10)
print(bump(), bump(5), counter()())

calls = []


def default_each_call(when=None, seen=[]):
    seen.append(len(seen))
    return seen


print(default_each_call(), default_each_call())


def traced(function):
    @functools.wraps(function)
    def wrapper(*args, **kwargs):
        calls.append(function.__name__)
        return function(*args, **kwargs)

    return wrapper


@traced
def fib(n):
    "The nth Fibonacci number."
    return n if n < 2 else fib(n - 1) + fib(n - 2)


print(fib(10), len(calls), fib.__name__, fib.__doc__)


def squares(limit):
    n = 0
    while n < limit:
        got = yield n * n
        if got:
            n += got
        n += 1


gen = squares(10)
print(next(gen), next(gen), gen.send(2), list(gen))


def chain(*iterables):
    for iterable in iterables:
        yield from iterable


print(list(chain("ab", [1, 2], (x for x in range(2)))))
print(sorted([3, 1, 2], key=lambda v: -v), list(map(lambda a, b: a * b, [1, 2], [3, 4])))

total = 0


def add_global(n):
    global total
    total += n


for n in range(4):
    add_global(n)
print(total)


def depth(n):
    return 0 if n == 0 else 1 + depth(n - 1)


print(depth(500))
print((lambda *a, **k: (a, k))(1, 2, x=3))
print(f"{fib(5)} {'padded':>10} {3.14159:.2f} {255:#x}")
a, (b, *c), d = 1, (2, 3, 4), 5
print(a, b, c, d)
first, *middle, last = range(6)
print(first, middle, last)
